use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use serde::Deserialize;
use serde_json::{Value, json};
use shellout_core::db;
use shellout_core::models::Transaction;

use crate::error::{ApiError, ok_json, require_nonempty};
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

/// Lists all transactions, tagged with an `ETag` derived from the global
/// changeset sequence. A client that sends a matching `If-None-Match` gets a
/// `304 Not Modified` with no body, letting periodic polls skip the payload
/// (and the DB read) when nothing has changed since the last fetch.
async fn list_transactions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let conn = state.read_conn()?;
    let etag = format!("\"{}\"", db::latest_changeset_seq(&conn)?);

    let if_none_match = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok());
    if if_none_match == Some(etag.as_str()) {
        return Ok((StatusCode::NOT_MODIFIED, [(header::ETAG, etag)]).into_response());
    }

    let transactions = db::load_all_transactions(&conn)?;
    Ok(([(header::ETAG, etag)], Json(transactions)).into_response())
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
    require_nonempty(&body.category, "category")?;
    state.with_write(|conn| {
        db::update_user_category(conn, &id, &body.category)?;
        db::set_transaction_cleared(conn, &id, true)?;
        Ok(())
    })?;
    Ok(ok_json())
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
    Ok(ok_json())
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
    Ok(ok_json())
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
    Ok(ok_json())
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
    require_nonempty(&body.category, "category")?;
    state.with_write(|conn| {
        let refs: Vec<&str> = body.ids.iter().map(|s| s.as_str()).collect();
        db::update_user_category_bulk(conn, &refs, &body.category)
    })?;
    Ok(ok_json())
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
    Ok(ok_json())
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
    Ok(ok_json())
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
    require_nonempty(&body.old_payee, "old_payee")?;
    require_nonempty(&body.new_payee, "new_payee")?;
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
