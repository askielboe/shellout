use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use serde_json::{Value, json};
use shellout_core::db;
use shellout_core::models::CategoryTarget;

use crate::error::ApiError;
use crate::state::AppState;

/// Target route handlers.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/targets", get(list_targets).post(create_target))
        .route(
            "/api/v1/targets/{id}",
            put(update_target).delete(delete_target),
        )
}

async fn list_targets(
    State(state): State<AppState>,
) -> Result<Json<Vec<CategoryTarget>>, ApiError> {
    let conn = state.read_conn()?;
    let targets = db::load_category_targets(&conn)?;
    Ok(Json(targets))
}

async fn create_target(
    State(state): State<AppState>,
    Json(target): Json<CategoryTarget>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::save_category_target(conn, &target))?;
    Ok(Json(json!({ "ok": true })))
}

async fn update_target(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(target): Json<CategoryTarget>,
) -> Result<Json<Value>, ApiError> {
    if id != target.id {
        return Err(ApiError::BadRequest(format!(
            "URL id '{}' does not match body id '{}'",
            id, target.id
        )));
    }
    state.with_write(|conn| db::save_category_target(conn, &target))?;
    Ok(Json(json!({ "ok": true })))
}

async fn delete_target(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::delete_category_target(conn, &id))?;
    Ok(Json(json!({ "ok": true })))
}
