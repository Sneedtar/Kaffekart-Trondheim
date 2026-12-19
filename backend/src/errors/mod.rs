//! Felles feiltype for API-et. Alle feil returneres som
//! `{"error": {"code": "...", "message": "...", "details": ...}}`.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    NotFound(String),
    #[error("Ugyldig forespørsel")]
    Validation(Vec<FieldError>),
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Conflict(String),
    #[error("Ikke autorisert")]
    Unauthorized,
    #[error("For mange forespørsler – prøv igjen om {retry_after_secs} sekunder")]
    RateLimited { retry_after_secs: u64 },
    #[error("Databasefeil")]
    Database(#[from] sqlx::Error),
    #[error("Intern feil")]
    Internal(#[from] anyhow::Error),
}

#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct FieldError {
    pub field: &'static str,
    pub message: String,
}

impl FieldError {
    pub fn new(field: &'static str, message: impl Into<String>) -> Self {
        Self { field, message: message.into() }
    }
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            AppError::Validation(_) => (StatusCode::UNPROCESSABLE_ENTITY, "validation_error"),
            AppError::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            AppError::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            AppError::RateLimited { .. } => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            AppError::Database(_) | AppError::Internal(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "internal_error")
            }
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code) = self.status_and_code();

        // Logg serverfeil med detaljer, men lekk dem ikke til klienten.
        match &self {
            AppError::Database(e) => tracing::error!(error = %e, "databasefeil"),
            AppError::Internal(e) => tracing::error!(error = ?e, "intern feil"),
            _ => {}
        }

        let details = match &self {
            AppError::Validation(errs) => json!(errs),
            _ => serde_json::Value::Null,
        };

        let body = Json(json!({
            "error": { "code": code, "message": self.to_string(), "details": details }
        }));

        let mut resp = (status, body).into_response();
        if let AppError::RateLimited { retry_after_secs } = self {
            if let Ok(v) = retry_after_secs.to_string().parse() {
                resp.headers_mut().insert(axum::http::header::RETRY_AFTER, v);
            }
        }
        resp
    }
}

/// Samler valideringsfeil og returnerer `Err` hvis noen ble funnet.
#[derive(Default)]
pub struct Validator {
    errors: Vec<FieldError>,
}

impl Validator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn check(&mut self, ok: bool, field: &'static str, message: impl Into<String>) -> &mut Self {
        if !ok {
            self.errors.push(FieldError::new(field, message));
        }
        self
    }

    pub fn finish(self) -> AppResult<()> {
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(AppError::Validation(self.errors))
        }
    }
}
