mod accounts;
mod budget_view;
mod budgets;
mod categories;
mod health;
mod schedules;
mod settings;
pub mod sync;
mod targets;
mod transactions;

use axum::Router;
use axum::middleware;

use crate::auth::auth_middleware;
use crate::server_seq::add_latest_seq_header;
use crate::state::AppState;

/// Assembles the full API router.
///
/// Health check is outside the auth layer. All other routes require
/// a valid bearer token and carry an `X-Latest-Seq` header so clients can
/// detect stale background-reload snapshots.
pub fn api_router(state: AppState) -> Router {
    let authenticated = Router::new()
        .merge(transactions::router())
        .merge(budgets::router())
        .merge(budget_view::router())
        .merge(categories::router())
        .merge(schedules::router())
        .merge(targets::router())
        .merge(accounts::router())
        .merge(settings::router())
        .merge(sync::router())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            add_latest_seq_header,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .with_state(state);

    Router::new().merge(health::router()).merge(authenticated)
}
