use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::extract::{ValidPath, ValidQuery};
use super::envelope;
use crate::database::{self, cafes::CafeFilter, prices::PriceFilter};
use crate::errors::{AppError, AppResult, Validator};
use crate::models::is_valid_coffee_type;
use crate::services::geo;
use crate::AppState;

pub const MAX_RADIUS_M: f64 = 20_000.0;
pub const MAX_LIMIT: i64 = 200;

#[derive(Debug, Deserialize)]
pub struct ListCafesQuery {
    pub q: Option<String>,
    pub neighborhood: Option<String>,
    pub coffee_type: Option<String>,
    #[serde(default)]
    pub with_prices: bool,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// Validerer felles parametre og gjør om bydel-slug til navn.
pub fn resolve_neighborhood(v: &mut Validator, raw: Option<&str>) -> Option<String> {
    let raw = raw?.trim();
    if raw.is_empty() || raw == "sentrum" || raw == "alle" {
        return None;
    }
    if raw == geo::OTHER_NEIGHBORHOOD || raw == "andre" {
        return Some(geo::OTHER_NEIGHBORHOOD.to_string());
    }
    match geo::find_neighborhood(raw) {
        Some(n) => Some(n.name.to_string()),
        None => {
            v.check(false, "neighborhood", "Ukjent bydel");
            None
        }
    }
}

pub fn validate_coffee_type(v: &mut Validator, raw: Option<&str>) -> Option<String> {
    let raw = raw.map(str::trim).filter(|s| !s.is_empty() && *s != "alle")?;
    v.check(is_valid_coffee_type(raw), "coffee_type", "Ukjent kaffetype");
    Some(raw.to_string())
}

pub fn validate_paging(v: &mut Validator, limit: Option<i64>, offset: Option<i64>, default: i64) -> (i64, i64) {
    let limit = limit.unwrap_or(default);
    let offset = offset.unwrap_or(0);
    v.check((1..=MAX_LIMIT).contains(&limit), "limit", format!("limit må være mellom 1 og {MAX_LIMIT}"))
        .check((0..=100_000).contains(&offset), "offset", "Ugyldig offset");
    (limit, offset)
}

pub fn validate_point(v: &mut Validator, lat: f64, lng: f64) {
    v.check(lat.is_finite() && (-90.0..=90.0).contains(&lat), "lat", "Ugyldig breddegrad")
        .check(lng.is_finite() && (-180.0..=180.0).contains(&lng), "lng", "Ugyldig lengdegrad");
}

pub async fn list(
    State(state): State<AppState>,
    ValidQuery(q): ValidQuery<ListCafesQuery>,
) -> AppResult<Json<Value>> {
    let mut v = Validator::new();
    let neighborhood = resolve_neighborhood(&mut v, q.neighborhood.as_deref());
    let coffee_type = validate_coffee_type(&mut v, q.coffee_type.as_deref());
    let (limit, offset) = validate_paging(&mut v, q.limit, q.offset, 100);
    let query = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    v.check(query.as_ref().map(|s| s.chars().count() <= 100).unwrap_or(true), "q", "Søket er for langt");
    v.finish()?;

    let cache_key = format!("cafes:{query:?}:{neighborhood:?}:{coffee_type:?}:{}:{limit}:{offset}", q.with_prices);
    if let Some(v) = state.cache.get(&cache_key) {
        return Ok(Json(v));
    }

    let cafes = database::cafes::list(
        &state.pool,
        &CafeFilter {
            query,
            neighborhood,
            coffee_type: coffee_type.clone(),
            only_with_prices: q.with_prices,
            near: None,
            sort_by_distance: false,
            limit,
            offset,
        },
    )
    .await?;
    let body = envelope(&cafes, json!({ "count": cafes.len(), "limit": limit, "offset": offset, "coffee_type": coffee_type }));
    state.cache.insert(cache_key, body.clone());
    Ok(Json(body))
}

#[derive(Debug, Deserialize)]
pub struct NearbyQuery {
    pub lat: f64,
    pub lng: f64,
    pub radius_m: Option<f64>,
    pub coffee_type: Option<String>,
    #[serde(default)]
    pub with_prices: bool,
    pub limit: Option<i64>,
}

pub async fn nearby(
    State(state): State<AppState>,
    ValidQuery(q): ValidQuery<NearbyQuery>,
) -> AppResult<Json<Value>> {
    let mut v = Validator::new();
    validate_point(&mut v, q.lat, q.lng);
    let radius = q.radius_m.unwrap_or(1500.0);
    v.check((50.0..=MAX_RADIUS_M).contains(&radius), "radius_m", "radius_m må være mellom 50 og 20000");
    let coffee_type = validate_coffee_type(&mut v, q.coffee_type.as_deref());
    let (limit, _) = validate_paging(&mut v, q.limit, None, 50);
    v.finish()?;

    let cafes = database::cafes::list(
        &state.pool,
        &CafeFilter {
            query: None,
            neighborhood: None,
            coffee_type: coffee_type.clone(),
            only_with_prices: q.with_prices,
            near: Some((q.lat, q.lng, Some(radius))),
            sort_by_distance: true,
            limit,
            offset: 0,
        },
    )
    .await?;
    Ok(Json(envelope(
        &cafes,
        json!({ "count": cafes.len(), "center": { "lat": q.lat, "lng": q.lng }, "radius_m": radius, "coffee_type": coffee_type }),
    )))
}

pub async fn get_one(
    State(state): State<AppState>,
    ValidPath(id): ValidPath<i64>,
) -> AppResult<Json<Value>> {
    let cafe = database::cafes::get(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound("Fant ikke kaféen".into()))?;
    let mut statuses = database::prices::default_statuses();
    statuses.push("disputed".into());
    let prices = database::prices::list(
        &state.pool,
        &PriceFilter { cafe_id: Some(id), statuses, limit: 100, ..Default::default() },
    )
    .await?;
    Ok(Json(json!({ "data": { "cafe": cafe, "prices": prices } })))
}
