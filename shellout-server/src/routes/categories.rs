use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{delete, get, patch, post};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shellout_core::db;
use shellout_core::suggestion::CategorySuggester;

use crate::error::{ApiError, ok_json, require_nonempty};
use crate::state::AppState;

/// Category route handlers.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/categories", get(list_categories))
        .route("/api/v1/categories/rename", post(rename_category))
        .route("/api/v1/categories/reassign", post(reassign_category))
        .route("/api/v1/categories/{name}", delete(unassign_category))
        .route("/api/v1/categories/{name}/hidden", patch(toggle_hidden))
        .route("/api/v1/categories/{name}/ignored", patch(toggle_ignored))
        .route("/api/v1/categories/{name}/inflow", patch(toggle_inflow))
        .route("/api/v1/categories/order", get(get_order).put(save_order))
        .route(
            "/api/v1/categories/suggestions/{tx_id}",
            get(get_suggestions),
        )
}

#[derive(Serialize)]
struct CategoriesResponse {
    categories: Vec<String>,
    hidden: Vec<String>,
    ignored: Vec<String>,
    inflow: Vec<String>,
}

async fn list_categories(
    State(state): State<AppState>,
) -> Result<Json<CategoriesResponse>, ApiError> {
    let conn = state.read_conn()?;
    let categories = db::load_categories(&conn)?;
    let hidden = db::load_hidden_categories(&conn)?;
    let ignored = db::load_ignored_categories(&conn)?;
    let inflow = db::load_inflow_categories(&conn)?;
    Ok(Json(CategoriesResponse {
        categories,
        hidden,
        ignored,
        inflow,
    }))
}

#[derive(Deserialize)]
struct RenameCategoryBody {
    old_name: String,
    new_name: String,
}

async fn rename_category(
    State(state): State<AppState>,
    Json(body): Json<RenameCategoryBody>,
) -> Result<Json<Value>, ApiError> {
    require_nonempty(&body.old_name, "old_name")?;
    require_nonempty(&body.new_name, "new_name")?;
    let affected =
        state.with_write(|conn| db::rename_category(conn, &body.old_name, &body.new_name))?;
    Ok(Json(json!({ "ok": true, "affected_ids": affected })))
}

#[derive(Deserialize)]
struct ReassignCategoryBody {
    old_category: String,
    new_category: String,
}

async fn reassign_category(
    State(state): State<AppState>,
    Json(body): Json<ReassignCategoryBody>,
) -> Result<Json<Value>, ApiError> {
    require_nonempty(&body.old_category, "old_category")?;
    require_nonempty(&body.new_category, "new_category")?;
    let affected = state
        .with_write(|conn| db::reassign_category(conn, &body.old_category, &body.new_category))?;
    Ok(Json(json!({ "ok": true, "affected_ids": affected })))
}

async fn unassign_category(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let affected = state.with_write(|conn| db::unassign_category(conn, &name))?;
    Ok(Json(json!({ "ok": true, "affected_ids": affected })))
}

#[derive(Deserialize)]
struct ToggleBody {
    enabled: bool,
}

async fn toggle_hidden(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<ToggleBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| {
        if body.enabled {
            db::hide_category(conn, &name)
        } else {
            db::unhide_category(conn, &name)
        }
    })?;
    Ok(ok_json())
}

async fn toggle_ignored(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<ToggleBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| {
        if body.enabled {
            db::ignore_category(conn, &name)
        } else {
            db::unignore_category(conn, &name)
        }
    })?;
    Ok(ok_json())
}

async fn toggle_inflow(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<ToggleBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| {
        if body.enabled {
            db::add_inflow_category(conn, &name)
        } else {
            db::remove_inflow_category(conn, &name)
        }
    })?;
    Ok(ok_json())
}

#[derive(Deserialize)]
struct OrderBody {
    order: Vec<String>,
}

async fn get_order(State(state): State<AppState>) -> Result<Json<Vec<String>>, ApiError> {
    let conn = state.read_conn()?;
    let order = db::load_category_order(&conn)?;
    Ok(Json(order))
}

async fn save_order(
    State(state): State<AppState>,
    Json(body): Json<OrderBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::save_category_order(conn, &body.order))?;
    Ok(ok_json())
}

async fn get_suggestions(
    State(state): State<AppState>,
    Path(tx_id): Path<String>,
) -> Result<Json<Vec<String>>, ApiError> {
    let conn = state.read_conn()?;
    let current = db::load_transaction_by_id(&conn, &tx_id)?
        .ok_or_else(|| ApiError::NotFound(format!("Transaction '{}' not found", tx_id)))?;
    let all_transactions = db::load_all_transactions(&conn)?;
    let suggester = CategorySuggester::new(&current, &all_transactions);
    Ok(Json(suggester.sorted_categories()))
}
