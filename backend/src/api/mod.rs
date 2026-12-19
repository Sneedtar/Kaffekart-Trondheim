//! REST API.

pub mod admin;
pub mod cafes;
pub mod extract;
pub mod meta;
pub mod prices;

use axum::http::{header, HeaderValue, Method};
use axum::routing::{get, post};
use axum::Router;
use std::time::Duration;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

use crate::AppState;

pub fn router(state: AppState) -> Router {
    let origins: Vec<HeaderValue> =
        state.config.cors_origins.iter().filter_map(|o| o.parse().ok()).collect();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
        .max_age(Duration::from_secs(3600));

    let api = Router::new()
        .route("/health", get(meta::health))
        .route("/status", get(meta::status))
        .route("/coffee-types", get(meta::coffee_types))
        .route("/neighborhoods", get(meta::neighborhoods))
        .route("/cafes", get(cafes::list))
        .route("/cafes/nearby", get(cafes::nearby))
        .route("/cafes/{id}", get(cafes::get_one))
        .route("/prices", get(prices::list))
        .route("/prices/cheapest", get(prices::cheapest))
        .route("/prices/history", get(prices::history))
        .route("/prices/submit", post(prices::submit))
        .route("/prices/report", post(prices::report))
        .route("/admin/submissions", get(admin::list_submissions))
        .route("/admin/submissions/{id}/approve", post(admin::approve))
        .route("/admin/submissions/{id}/reject", post(admin::reject))
        .route("/admin/collect/{name}", post(admin::collect));

    Router::new()
        .nest("/api", api)
        .fallback(meta::not_found)
        .layer(axum::middleware::from_fn_with_state(state.clone(), crate::middleware::rate_limit::rate_limit))
        .layer(RequestBodyLimitLayer::new(16 * 1024))
        .layer(TimeoutLayer::with_status_code(axum::http::StatusCode::REQUEST_TIMEOUT, Duration::from_secs(15)))
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .layer(PropagateRequestIdLayer::x_request_id())
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
        .with_state(state)
}

/// Standard innpakning: `{"data": ..., "meta": ...}`.
pub fn envelope<T: serde::Serialize>(data: T, meta: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "data": data, "meta": meta })
}
