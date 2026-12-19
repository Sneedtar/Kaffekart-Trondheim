//! Moderator-endepunkter. Krever `Authorization: Bearer $ADMIN_TOKEN`.

use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::extract::{ValidPath, ValidQuery};
use crate::collectors::{self, CollectorKind};
use crate::database;
use crate::errors::{AppError, AppResult};
use crate::services;
use crate::AppState;

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn require_admin(state: &AppState, headers: &HeaderMap) -> AppResult<()> {
    let Some(expected) = state.config.admin_token.as_deref() else {
        return Err(AppError::NotFound("Endepunktet finnes ikke".into()));
    };
    let provided = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    if constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
        Ok(())
    } else {
        Err(AppError::Unauthorized)
    }
}

#[derive(Deserialize)]
pub struct SubmissionsQuery {
    pub status: Option<String>,
}

pub async fn list_submissions(
    State(state): State<AppState>,
    headers: HeaderMap,
    ValidQuery(q): ValidQuery<SubmissionsQuery>,
) -> AppResult<Json<Value>> {
    require_admin(&state, &headers)?;
    let status = q.status.unwrap_or_else(|| "pending".into());
    if !["pending", "accepted", "approved", "rejected"].contains(&status.as_str()) {
        return Err(AppError::BadRequest("Ukjent status".into()));
    }
    let rows = database::submissions::list_by_status(&state.pool, &status, 200).await?;
    Ok(Json(json!({ "data": rows, "meta": { "count": rows.len(), "status": status } })))
}

pub async fn approve(
    State(state): State<AppState>,
    headers: HeaderMap,
    ValidPath(id): ValidPath<i64>,
) -> AppResult<Json<Value>> {
    require_admin(&state, &headers)?;
    let price_id = services::prices::approve_submission(&state.pool, id).await?;
    state.invalidate_cache();
    Ok(Json(json!({ "data": { "submission_id": id, "price_id": price_id, "status": "approved" } })))
}

pub async fn reject(
    State(state): State<AppState>,
    headers: HeaderMap,
    ValidPath(id): ValidPath<i64>,
) -> AppResult<Json<Value>> {
    require_admin(&state, &headers)?;
    services::prices::reject_submission(&state.pool, id).await?;
    Ok(Json(json!({ "data": { "submission_id": id, "status": "rejected" } })))
}

/// Starter en collector manuelt i bakgrunnen.
pub async fn collect(
    State(state): State<AppState>,
    headers: HeaderMap,
    ValidPath(name): ValidPath<String>,
) -> AppResult<Json<Value>> {
    require_admin(&state, &headers)?;
    let kind = CollectorKind::parse(&name)
        .ok_or_else(|| AppError::BadRequest("Ukjent collector (osm, google, website, submissions)".into()))?;
    let st = state.clone();
    tokio::spawn(async move {
        if let Err(e) = collectors::run(&st, kind).await {
            tracing::error!(collector = kind.name(), error = ?e, "manuell kjøring feilet");
        }
    });
    Ok(Json(json!({ "data": { "collector": kind.name(), "started": true } })))
}

#[cfg(test)]
mod tests {
    #[test]
    fn ct_eq() {
        assert!(super::constant_time_eq(b"abc", b"abc"));
        assert!(!super::constant_time_eq(b"abc", b"abd"));
        assert!(!super::constant_time_eq(b"abc", b"ab"));
    }
}
