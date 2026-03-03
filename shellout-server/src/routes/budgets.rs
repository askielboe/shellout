use std::collections::HashMap;

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use shellout_core::db;

use crate::error::{ApiError, validate_month};
use crate::state::AppState;

/// Budget route handlers.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/budgets", get(list_budgets))
        .route(
            "/api/v1/budgets/{category}/{month}",
            put(save_budget).delete(delete_budget),
        )
        .route("/api/v1/budgets/bulk", post(bulk_save_budgets))
}

async fn list_budgets(
    State(state): State<AppState>,
) -> Result<Json<HashMap<String, HashMap<String, Decimal>>>, ApiError> {
    let conn = state.read_conn()?;
    let budgets = db::load_all_budgets(&conn)?;
    Ok(Json(budgets))
}

#[derive(Deserialize)]
struct BudgetBody {
    amount: String,
}

async fn save_budget(
    State(state): State<AppState>,
    Path((category, month)): Path<(String, String)>,
    Json(body): Json<BudgetBody>,
) -> Result<Json<Value>, ApiError> {
    validate_month(&month)?;
    let amount: Decimal = body
        .amount
        .parse()
        .map_err(|e| ApiError::BadRequest(format!("Invalid amount '{}': {}", body.amount, e)))?;
    state.with_write(|conn| db::save_budget(conn, &category, &month, amount))?;
    Ok(Json(json!({ "ok": true })))
}

async fn delete_budget(
    State(state): State<AppState>,
    Path((category, month)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    validate_month(&month)?;
    state.with_write(|conn| db::delete_budget(conn, &category, &month))?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct BulkBudgetEntry {
    category: String,
    month: String,
    amount: String,
}

#[derive(Deserialize)]
struct BulkBudgetBody {
    budgets: Vec<BulkBudgetEntry>,
}

async fn bulk_save_budgets(
    State(state): State<AppState>,
    Json(body): Json<BulkBudgetBody>,
) -> Result<Json<Value>, ApiError> {
    // Validate and parse all entries upfront to fail fast on invalid input
    let parsed: Vec<(&str, &str, Decimal)> = body
        .budgets
        .iter()
        .map(|entry| {
            validate_month(&entry.month)?;
            let amount: Decimal = entry.amount.parse().map_err(|e| {
                ApiError::BadRequest(format!("Invalid amount '{}': {}", entry.amount, e))
            })?;
            Ok((entry.category.as_str(), entry.month.as_str(), amount))
        })
        .collect::<Result<Vec<_>, ApiError>>()?;

    state.with_write(|conn| {
        for (category, month, amount) in &parsed {
            db::save_budget(conn, category, month, *amount)?;
        }
        Ok(())
    })?;
    Ok(Json(json!({ "ok": true, "count": parsed.len() })))
}
