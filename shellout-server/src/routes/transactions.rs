use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{get, patch, post};
use serde::Deserialize;
use serde_json::{Value, json};
use shellout_core::db;
use shellout_core::models::Transaction;

use crate::error::ApiError;
use crate::state::AppState;

/// Transaction route handlers.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/transactions", get(list_transactions))
        .route("/api/v1/transactions/{id}", get(get_transaction))
        .route("/api/v1/transactions/{id}/category", patch(update_category))
        .route("/api/v1/transactions/{id}/cleared", patch(update_cleared))
        .route(
            "/api/v1/transactions/{id}/next-month",
            patch(update_next_month),
        )
        .route("/api/v1/transactions/{id}/notes", patch(update_notes))
        .route(
            "/api/v1/transactions/bulk/category",
            post(bulk_update_category),
        )
        .route(
            "/api/v1/transactions/bulk/cleared",
            post(bulk_update_cleared),
        )
        .route(
            "/api/v1/transactions/bulk/next-month",
            post(bulk_update_next_month),
        )
        .route("/api/v1/transactions/rename-payee", post(rename_payee))
        .route("/api/v1/transactions/import", post(import_transactions))
        .route("/api/v1/payees", get(list_payees))
}

async fn list_transactions(
    State(state): State<AppState>,
) -> Result<Json<Vec<Transaction>>, ApiError> {
    let conn = state.read_conn()?;
    let transactions = db::load_all_transactions(&conn)?;
    Ok(Json(transactions))
}

async fn get_transaction(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Transaction>, ApiError> {
    let conn = state.read_conn()?;
    let tx = db::load_transaction_by_id(&conn, &id)?
        .ok_or_else(|| ApiError::NotFound(format!("Transaction '{}' not found", id)))?;
    Ok(Json(tx))
}

#[derive(Deserialize)]
struct CategoryBody {
    category: String,
}

async fn update_category(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<CategoryBody>,
) -> Result<Json<Value>, ApiError> {
    if body.category.is_empty() {
        return Err(ApiError::BadRequest("category cannot be empty".into()));
    }
    state.with_write(|conn| {
        db::update_user_category(conn, &id, &body.category)?;
        db::set_transaction_cleared(conn, &id, true)?;
        Ok(())
    })?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ClearedBody {
    cleared: bool,
}

async fn update_cleared(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ClearedBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::set_transaction_cleared(conn, &id, body.cleared))?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct NextMonthBody {
    next_month: bool,
}

async fn update_next_month(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<NextMonthBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::set_transaction_next_month(conn, &id, body.next_month))?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct NotesBody {
    notes: Option<String>,
}

async fn update_notes(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<NotesBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::set_transaction_notes(conn, &id, body.notes.as_deref()))?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct BulkCategoryBody {
    ids: Vec<String>,
    category: String,
}

async fn bulk_update_category(
    State(state): State<AppState>,
    Json(body): Json<BulkCategoryBody>,
) -> Result<Json<Value>, ApiError> {
    if body.category.is_empty() {
        return Err(ApiError::BadRequest("category cannot be empty".into()));
    }
    state.with_write(|conn| {
        let refs: Vec<&str> = body.ids.iter().map(|s| s.as_str()).collect();
        db::update_user_category_bulk(conn, &refs, &body.category)
    })?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct BulkClearedBody {
    ids: Vec<String>,
    cleared: bool,
}

async fn bulk_update_cleared(
    State(state): State<AppState>,
    Json(body): Json<BulkClearedBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| {
        let refs: Vec<&str> = body.ids.iter().map(|s| s.as_str()).collect();
        db::set_transactions_cleared_bulk(conn, &refs, body.cleared)
    })?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct BulkNextMonthBody {
    ids: Vec<String>,
    next_month: bool,
}

async fn bulk_update_next_month(
    State(state): State<AppState>,
    Json(body): Json<BulkNextMonthBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| {
        let refs: Vec<&str> = body.ids.iter().map(|s| s.as_str()).collect();
        db::set_transactions_next_month_bulk(conn, &refs, body.next_month)
    })?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct RenamePayeeBody {
    old_payee: String,
    new_payee: String,
}

async fn rename_payee(
    State(state): State<AppState>,
    Json(body): Json<RenamePayeeBody>,
) -> Result<Json<Value>, ApiError> {
    if body.old_payee.is_empty() {
        return Err(ApiError::BadRequest("old_payee cannot be empty".into()));
    }
    if body.new_payee.is_empty() {
        return Err(ApiError::BadRequest("new_payee cannot be empty".into()));
    }
    let affected =
        state.with_write(|conn| db::rename_payee(conn, &body.old_payee, &body.new_payee))?;
    Ok(Json(json!({ "ok": true, "affected_ids": affected })))
}

async fn list_payees(State(state): State<AppState>) -> Result<Json<Vec<String>>, ApiError> {
    let conn = state.read_conn()?;
    let payees = db::load_payees(&conn)?;
    Ok(Json(payees))
}

async fn import_transactions(
    State(state): State<AppState>,
    body: String,
) -> Result<Json<Value>, ApiError> {
    let (imported, skipped) = state.with_write(|conn| db::import_transactions(conn, &body))?;
    Ok(Json(json!({ "imported": imported, "skipped": skipped })))
}
