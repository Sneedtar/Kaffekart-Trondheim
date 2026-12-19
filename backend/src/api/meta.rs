use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::database;
use crate::errors::{AppError, AppResult};
use crate::services::geo::{CITY_CENTER, NEIGHBORHOODS, OTHER_NEIGHBORHOOD};
use crate::AppState;

pub async fn health(State(state): State<AppState>) -> AppResult<Json<Value>> {
    sqlx::query("SELECT 1").execute(&state.pool).await?;
    Ok(Json(json!({ "status": "ok", "time": chrono::Utc::now() })))
}

pub async fn not_found() -> AppError {
    AppError::NotFound("Endepunktet finnes ikke".into())
}

pub async fn coffee_types(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let key = "coffee-types".to_string();
    if let Some(v) = state.cache.get(&key) {
        return Ok(Json(v));
    }
    let types = database::prices::coffee_types(&state.pool).await?;
    let stats = database::prices::type_stats(&state.pool).await?;
    let data: Vec<Value> = types
        .into_iter()
        .map(|t| {
            let s = stats.iter().find(|s| s.coffee_type == t.code);
            let sv = s.and_then(|s| serde_json::to_value(s).ok()).unwrap_or(Value::Null);
            json!({
                "code": t.code,
                "name": t.name,
                "description": t.description,
                "typical_size_ml": t.typical_size_ml,
                "price_count": s.map(|s| s.prices).unwrap_or(0),
                "min_price_nok": sv.get("min_price_nok").cloned().unwrap_or(Value::Null),
                "avg_price_nok": sv.get("avg_price_nok").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    let body = json!({ "data": data });
    state.cache.insert(key, body.clone());
    Ok(Json(body))
}

pub async fn neighborhoods(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let counts = database::cafes::neighborhood_counts(&state.pool).await?;
    let count_for = |name: &str| {
        counts.iter().find(|(n, _)| n.as_deref() == Some(name)).map(|(_, c)| *c).unwrap_or(0)
    };
    let mut data: Vec<Value> = vec![json!({
        "slug": CITY_CENTER.slug, "name": CITY_CENTER.name,
        "latitude": CITY_CENTER.latitude, "longitude": CITY_CENTER.longitude,
        "zoom": CITY_CENTER.zoom, "overview": true,
        "cafe_count": counts.iter().map(|(_, c)| c).sum::<i64>(),
    })];
    data.extend(NEIGHBORHOODS.iter().map(|n| {
        json!({
            "slug": n.slug, "name": n.name, "latitude": n.latitude, "longitude": n.longitude,
            "zoom": n.zoom, "overview": false, "cafe_count": count_for(n.name),
        })
    }));
    Ok(Json(json!({ "data": data, "meta": { "other": OTHER_NEIGHBORHOOD, "other_count": count_for(OTHER_NEIGHBORHOOD) } })))
}

/// Datastatus: antall kaféer/priser og siste kjøring av hver collector.
pub async fn status(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let cafes = database::cafes::count(&state.pool).await?;
    let stats = database::prices::type_stats(&state.pool).await?;
    let runs = database::runs::latest(&state.pool).await?;
    let pending = database::submissions::pending_count(&state.pool).await?;
    let by_status: Vec<(String, i64)> = sqlx::query_as(
        "SELECT verification_status, COUNT(*) FROM coffee_prices GROUP BY verification_status ORDER BY 1",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(json!({
        "data": {
            "cafes": cafes,
            "prices": stats.iter().map(|s| s.prices).sum::<i64>(),
            "prices_by_status": by_status.into_iter().collect::<std::collections::BTreeMap<_, _>>(),
            "pending_submissions": pending,
            "collectors": runs,
            "collectors_enabled": state.config.collectors.enabled,
            "google_places_enabled": state.config.google_places_api_key.is_some(),
        }
    })))
}
