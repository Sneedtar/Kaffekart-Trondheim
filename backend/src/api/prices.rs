use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

use super::cafes::{resolve_neighborhood, validate_coffee_type, validate_paging, validate_point, MAX_RADIUS_M};
use super::envelope;
use super::extract::{ValidJson, ValidQuery};
use crate::database::{self, prices::{PriceFilter, PriceSort}};
use crate::errors::{AppResult, Validator};
use crate::middleware::client_ip::ClientIp;
use crate::models::{
    is_valid_coffee_type, PriceView, ReportPriceRequest, SubmitPriceRequest, VerificationStatus, COFFEE_TYPES,
};
use crate::services;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ListPricesQuery {
    pub coffee_type: Option<String>,
    pub size_ml: Option<i32>,
    pub neighborhood: Option<String>,
    /// Kommaseparert liste, f.eks. `verified,source`. Standard: alt unntatt `disputed`.
    pub status: Option<String>,
    pub cafe_id: Option<i64>,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub max_distance_m: Option<f64>,
    pub max_price: Option<f64>,
    pub sort: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

fn build_filter(q: &ListPricesQuery, default_limit: i64) -> AppResult<PriceFilter> {
    let mut v = Validator::new();
    let coffee_type = validate_coffee_type(&mut v, q.coffee_type.as_deref());
    let neighborhood = resolve_neighborhood(&mut v, q.neighborhood.as_deref());
    let (limit, offset) = validate_paging(&mut v, q.limit, q.offset, default_limit);
    v.check(q.size_ml.map(|s| (10..=2000).contains(&s)).unwrap_or(true), "size_ml", "Ugyldig størrelse");

    let statuses = match q.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => database::prices::default_statuses(),
        Some("all") => ["verified", "source", "community", "unverified", "disputed"].map(String::from).to_vec(),
        Some(s) => {
            let list: Vec<String> = s.split(',').map(|x| x.trim().to_string()).collect();
            v.check(
                list.iter().all(|x| VerificationStatus::parse(x).is_some()),
                "status",
                "Ukjent verifiseringsstatus",
            );
            list
        }
    };

    let near = match (q.lat, q.lng) {
        (Some(lat), Some(lng)) => {
            validate_point(&mut v, lat, lng);
            Some((lat, lng))
        }
        (None, None) => None,
        _ => {
            v.check(false, "lat", "lat og lng må oppgis sammen");
            None
        }
    };
    if let Some(d) = q.max_distance_m {
        v.check(near.is_some(), "max_distance_m", "Krever lat og lng")
            .check((50.0..=MAX_RADIUS_M).contains(&d), "max_distance_m", "Må være mellom 50 og 20000");
    }
    let sort = match q.sort.as_deref() {
        None => PriceSort::Price,
        Some(s) => match PriceSort::parse(s) {
            Some(PriceSort::Distance) if near.is_none() => {
                v.check(false, "sort", "Sortering på avstand krever lat og lng");
                PriceSort::Price
            }
            Some(p) => p,
            None => {
                v.check(false, "sort", "Gyldige verdier: price, price_per_100ml, distance, updated");
                PriceSort::Price
            }
        },
    };
    let max_price = q.max_price.and_then(Decimal::from_f64);
    v.check(q.max_price.map(|p| p.is_finite() && p > 0.0).unwrap_or(true), "max_price", "Ugyldig maksimalpris");
    v.finish()?;

    Ok(PriceFilter {
        coffee_type,
        size_ml: q.size_ml,
        neighborhood,
        statuses,
        cafe_id: q.cafe_id,
        near,
        max_distance_m: q.max_distance_m,
        max_price,
        sort,
        limit,
        offset,
    })
}

pub async fn list(
    State(state): State<AppState>,
    ValidQuery(q): ValidQuery<ListPricesQuery>,
) -> AppResult<Json<Value>> {
    let filter = build_filter(&q, 50)?;
    let cache_key = format!("prices:{filter:?}");
    if let Some(v) = state.cache.get(&cache_key) {
        return Ok(Json(v));
    }
    let prices = database::prices::list(&state.pool, &filter).await?;
    let body = envelope(
        &prices,
        json!({ "count": prices.len(), "limit": filter.limit, "offset": filter.offset, "statuses": filter.statuses }),
    );
    state.cache.insert(cache_key, body.clone());
    Ok(Json(body))
}

/// Beholder bare den billigste prisen per kafé (en kafé kan ha flere størrelser).
pub fn one_per_cafe(prices: Vec<PriceView>, limit: usize) -> Vec<PriceView> {
    let mut seen = HashSet::new();
    prices.into_iter().filter(|p| seen.insert(p.cafe_id)).take(limit).collect()
}

/// Billigste kaffe. Med `coffee_type`: topplisten for den typen. Uten: de
/// billigste for hver kaffetype.
pub async fn cheapest(
    State(state): State<AppState>,
    ValidQuery(q): ValidQuery<ListPricesQuery>,
) -> AppResult<Json<Value>> {
    let requested_limit = q.limit.unwrap_or(if q.coffee_type.is_some() { 10 } else { 3 });
    let mut filter = build_filter(&ListPricesQuery { limit: Some(MAX_FETCH), offset: None, ..q }, MAX_FETCH)?;
    filter.sort = PriceSort::Price;
    let limit = requested_limit.clamp(1, 50) as usize;

    let cache_key = format!("cheapest:{filter:?}:{limit}");
    if let Some(v) = state.cache.get(&cache_key) {
        return Ok(Json(v));
    }

    let types: Vec<String> = match &filter.coffee_type {
        Some(t) => vec![t.clone()],
        None => COFFEE_TYPES.iter().map(|s| s.to_string()).collect(),
    };
    let names = database::prices::coffee_types(&state.pool).await?;

    let mut groups = Vec::new();
    for t in types {
        let f = PriceFilter { coffee_type: Some(t.clone()), ..filter.clone() };
        let rows = one_per_cafe(database::prices::list(&state.pool, &f).await?, limit);
        let name = names.iter().find(|n| n.code == t).map(|n| n.name.clone()).unwrap_or_else(|| t.clone());
        groups.push(json!({ "coffee_type": t, "coffee_type_name": name, "results": rows }));
    }
    let body = envelope(groups, json!({ "limit": limit, "statuses": filter.statuses }));
    state.cache.insert(cache_key, body.clone());
    Ok(Json(body))
}

const MAX_FETCH: i64 = 200;

#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    pub cafe_id: Option<i64>,
    pub coffee_type: Option<String>,
    pub days: Option<i32>,
}

/// Prisutvikling. Med `cafe_id`: alle registrerte prisendringer for kaféen.
/// Uten `cafe_id`: byomfattende snitt og laveste pris per dag for én kaffetype.
pub async fn history(
    State(state): State<AppState>,
    ValidQuery(q): ValidQuery<HistoryQuery>,
) -> AppResult<Json<Value>> {
    let mut v = Validator::new();
    let days = q.days.unwrap_or(365);
    v.check((1..=3650).contains(&days), "days", "days må være mellom 1 og 3650");
    if let Some(t) = &q.coffee_type {
        v.check(is_valid_coffee_type(t), "coffee_type", "Ukjent kaffetype");
    }
    v.check(q.cafe_id.is_some() || q.coffee_type.is_some(), "coffee_type", "Oppgi cafe_id og/eller coffee_type");
    v.finish()?;

    if q.cafe_id.is_some() {
        let points = database::prices::history(&state.pool, q.cafe_id, q.coffee_type.as_deref(), days).await?;
        return Ok(Json(envelope(&points, json!({ "kind": "cafe", "days": days, "count": points.len() }))));
    }
    let coffee_type = q.coffee_type.unwrap_or_default();
    let points = database::prices::city_history(&state.pool, &coffee_type, days).await?;
    Ok(Json(envelope(&points, json!({ "kind": "city", "coffee_type": coffee_type, "days": days, "count": points.len() }))))
}

pub async fn submit(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ValidJson(req): ValidJson<SubmitPriceRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let res = services::prices::submit(&state.pool, &state.config.submission_salt, &ip, req).await?;
    state.invalidate_cache();
    Ok((StatusCode::CREATED, Json(json!({ "data": res }))))
}

pub async fn report(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ValidJson(req): ValidJson<ReportPriceRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let res = services::prices::report(&state.pool, &state.config.submission_salt, &ip, req).await?;
    state.invalidate_cache();
    Ok((StatusCode::CREATED, Json(json!({ "data": res }))))
}
