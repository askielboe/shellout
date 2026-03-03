use axum::Router;
use axum::routing::get;

/// Health check router — outside authentication layer.
pub fn router() -> Router {
    Router::new().route("/health", get(health))
}

async fn health() -> &'static str {
    "ok"
}
