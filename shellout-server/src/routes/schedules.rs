use std::collections::HashSet;

use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use serde::Serialize;
use serde_json::{Value, json};
use shellout_core::db;
use shellout_core::models::ScheduledTransaction;
use shellout_core::recurring::{RecurringDetector, RecurringSuggestion};

use crate::error::ApiError;
use crate::state::AppState;

/// Schedule route handlers.
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/schedules",
            get(list_schedules).post(create_schedule),
        )
        .route(
            "/api/v1/schedules/{id}",
            put(update_schedule).delete(delete_schedule),
        )
        .route(
            "/api/v1/schedules/{id}/match/{tx_id}",
            post(match_transaction),
        )
        .route(
            "/api/v1/schedules/rename-payee",
            post(rename_schedule_payee),
        )
        .route("/api/v1/schedules/suggestions", get(get_suggestions))
        .route(
            "/api/v1/schedules/suggestions/{id}/ignore",
            post(ignore_suggestion),
        )
        .route("/api/v1/schedules/matched", get(get_matched_ids))
        .route("/api/v1/schedules/ignored", get(get_ignored_ids))
}

async fn list_schedules(
    State(state): State<AppState>,
) -> Result<Json<Vec<ScheduledTransaction>>, ApiError> {
    let conn = state.read_conn()?;
    let schedules = db::load_scheduled_transactions(&conn)?;
    Ok(Json(schedules))
}

async fn create_schedule(
    State(state): State<AppState>,
    Json(schedule): Json<ScheduledTransaction>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::save_scheduled_transaction(conn, &schedule))?;
    Ok(Json(json!({ "ok": true })))
}

async fn update_schedule(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(schedule): Json<ScheduledTransaction>,
) -> Result<Json<Value>, ApiError> {
    if id != schedule.id {
        return Err(ApiError::BadRequest(format!(
            "URL id '{}' does not match body id '{}'",
            id, schedule.id
        )));
    }
    state.with_write(|conn| db::save_scheduled_transaction(conn, &schedule))?;
    Ok(Json(json!({ "ok": true })))
}

async fn delete_schedule(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::delete_scheduled_transaction(conn, &id))?;
    Ok(Json(json!({ "ok": true })))
}

async fn match_transaction(
    State(state): State<AppState>,
    Path((schedule_id, tx_id)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::save_schedule_match(conn, &schedule_id, &tx_id))?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(serde::Deserialize)]
struct RenamePayeeBody {
    old_payee: String,
    new_payee: String,
}

async fn rename_schedule_payee(
    State(state): State<AppState>,
    Json(body): Json<RenamePayeeBody>,
) -> Result<Json<Value>, ApiError> {
    if body.old_payee.is_empty() {
        return Err(ApiError::BadRequest("old_payee cannot be empty".into()));
    }
    if body.new_payee.is_empty() {
        return Err(ApiError::BadRequest("new_payee cannot be empty".into()));
    }
    let affected = state
        .with_write(|conn| db::rename_schedule_payee(conn, &body.old_payee, &body.new_payee))?;
    Ok(Json(json!({ "ok": true, "affected_ids": affected })))
}

#[derive(Serialize)]
struct SuggestionsResponse {
    suggestions: Vec<RecurringSuggestion>,
    ignored: Vec<RecurringSuggestion>,
}

async fn get_suggestions(
    State(state): State<AppState>,
) -> Result<Json<SuggestionsResponse>, ApiError> {
    let conn = state.read_conn()?;
    let transactions = db::load_all_transactions(&conn)?;
    let schedules = db::load_scheduled_transactions(&conn)?;
    let matched_ids = db::load_matched_transaction_ids(&conn)?;
    let ignored_ids = db::load_ignored_recurring_suggestions(&conn)?;

    let detector = RecurringDetector::new(&transactions, matched_ids, &schedules, ignored_ids);
    let (suggestions, ignored) = detector.detect();

    Ok(Json(SuggestionsResponse {
        suggestions,
        ignored,
    }))
}

async fn ignore_suggestion(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    state.with_write(|conn| db::ignore_recurring_suggestion(conn, &id))?;
    Ok(Json(json!({ "ok": true })))
}

async fn get_matched_ids(State(state): State<AppState>) -> Result<Json<HashSet<String>>, ApiError> {
    let conn = state.read_conn()?;
    let ids = db::load_matched_transaction_ids(&conn)?;
    Ok(Json(ids))
}

async fn get_ignored_ids(State(state): State<AppState>) -> Result<Json<HashSet<String>>, ApiError> {
    let conn = state.read_conn()?;
    let ids = db::load_ignored_recurring_suggestions(&conn)?;
    Ok(Json(ids))
}
