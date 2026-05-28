use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use shellout_core::db::DbError;

/// API error types mapped to HTTP status codes.
pub enum ApiError {
    /// Database operation failed (500).
    Db(DbError),
    /// Requested resource not found (404).
    NotFound(String),
    /// Invalid request data (400).
    BadRequest(String),
    /// Duplicate resource (409).
    Conflict(String),
}

/// Standard success response envelope: `{ "ok": true }`.
pub fn ok_json() -> Json<Value> {
    Json(json!({ "ok": true }))
}

/// Validates that `value` is non-empty, returning a `BadRequest` naming `field` otherwise.
pub fn require_nonempty(value: &str, field: &str) -> Result<(), ApiError> {
    if value.is_empty() {
        return Err(ApiError::BadRequest(format!("{field} cannot be empty")));
    }
    Ok(())
}

/// Validates that `month` is in `YYYY-MM` format with a valid month (01–12).
pub fn validate_month(month: &str) -> Result<(), ApiError> {
    let format_err =
        || ApiError::BadRequest(format!("Invalid month '{month}': expected YYYY-MM format"));
    if month.len() != 7 {
        return Err(format_err());
    }
    let bytes = month.as_bytes();
    if bytes[4] != b'-' {
        return Err(format_err());
    }
    let year_ok = bytes[..4].iter().all(|b| b.is_ascii_digit());
    let month_ok = bytes[5..].iter().all(|b| b.is_ascii_digit());
    if !year_ok || !month_ok {
        return Err(format_err());
    }
    let mm: u32 = month[5..].parse().unwrap_or(0);
    if !(1..=12).contains(&mm) {
        return Err(ApiError::BadRequest(format!(
            "Invalid month '{month}': month must be 01–12"
        )));
    }
    Ok(())
}

impl From<DbError> for ApiError {
    fn from(err: DbError) -> Self {
        ApiError::Db(err)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ApiError::Db(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            ApiError::NotFound(msg) => (StatusCode::NOT_FOUND, msg),
            ApiError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),
            ApiError::Conflict(msg) => (StatusCode::CONFLICT, msg),
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}
