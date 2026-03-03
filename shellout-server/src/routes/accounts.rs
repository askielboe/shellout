use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{get, patch, put};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shellout_core::db;
use shellout_core::models::Account;

use crate::error::ApiError;
use crate::state::AppState;

/// Account route handlers.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/accounts", get(list_accounts))
        .route("/api/v1/accounts/{name}/archived", patch(toggle_archived))
        .route("/api/v1/accounts/order", put(save_order))
}

#[derive(Serialize)]
struct AccountsResponse {
    accounts: Vec<Account>,
    archived: Vec<String>,
    order: Vec<String>,
}

async fn list_accounts(State(state): State<AppState>) -> Result<Json<AccountsResponse>, ApiError> {
    let conn = state.read_conn()?;
    let accounts = db::load_accounts(&conn)?;
    let archived = db::load_archived_accounts(&conn)?;
    let order = db::load_account_order(&conn)?;
    Ok(Json(AccountsResponse {
        accounts,
        archived,
        order,
    }))
}

#[derive(Deserialize)]
struct ArchivedBody {
    archived: bool,
}

async fn toggle_archived(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<ArchivedBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| {
        if body.archived {
            db::archive_account(conn, &name)
        } else {
            db::unarchive_account(conn, &name)
        }
    })?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct OrderBody {
    order: Vec<String>,
}

async fn save_order(
    State(state): State<AppState>,
    Json(body): Json<OrderBody>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::save_account_order(conn, &body.order))?;
    Ok(Json(json!({ "ok": true })))
}
