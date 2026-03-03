use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::get;
use shellout_core::db::{self, BudgetViewData};

use crate::error::{ApiError, validate_month};
use crate::state::AppState;

/// Budget view route handler.
pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/budget-view/{month}", get(get_budget_view))
}

async fn get_budget_view(
    State(state): State<AppState>,
    Path(month): Path<String>,
) -> Result<Json<BudgetViewData>, ApiError> {
    validate_month(&month)?;
    let data = db::load_budget_view_data(state.db_path.clone(), month).map_err(ApiError::Db)?;
    Ok(Json(data))
}
