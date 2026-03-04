use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shellout_core::db;

use crate::error::ApiError;
use crate::state::AppState;

/// Settings route handlers.
///
/// Only exposes synced settings (budget_start_date, folded_headers).
/// TUI-only settings (panel sizes, sync creds) are not exposed.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/settings", get(get_settings))
        .route("/api/v1/settings/{key}", put(set_setting))
}

#[derive(Serialize)]
struct SettingsResponse {
    budget_start_date: Option<String>,
    folded_headers: Vec<String>,
    buffer_target: Option<String>,
}

async fn get_settings(State(state): State<AppState>) -> Result<Json<SettingsResponse>, ApiError> {
    let conn = state.read_conn()?;
    let budget_start_date = db::load_budget_start_date(&conn)?;
    let folded_headers = db::load_folded_headers(&conn)?;
    let buffer_target = db::load_buffer_target(&conn)?;
    Ok(Json(SettingsResponse {
        budget_start_date,
        folded_headers,
        buffer_target,
    }))
}

#[derive(Deserialize)]
struct SettingBody {
    value: Option<String>,
}

async fn set_setting(
    State(state): State<AppState>,
    Path(key): Path<String>,
    Json(body): Json<SettingBody>,
) -> Result<Json<Value>, ApiError> {
    match key.as_str() {
        "budget_start_date" => {
            state.with_write(|conn| db::save_budget_start_date(conn, body.value.as_deref()))?;
        }
        "folded_headers" => {
            let header = body.value.as_deref().ok_or_else(|| {
                ApiError::BadRequest("value is required for folded_headers".into())
            })?;
            state.with_write(|conn| db::fold_header(conn, header))?;
        }
        "unfolded_headers" => {
            let header = body.value.as_deref().ok_or_else(|| {
                ApiError::BadRequest("value is required for unfolded_headers".into())
            })?;
            state.with_write(|conn| db::unfold_header(conn, header))?;
        }
        "buffer_target" => {
            state.with_write(|conn| db::save_buffer_target(conn, body.value.as_deref()))?;
        }
        _ => {
            return Err(ApiError::BadRequest(format!("Unknown setting: {}", key)));
        }
    }
    Ok(Json(json!({ "ok": true })))
}
