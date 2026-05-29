use axum::extract::State;
use axum::http::{HeaderName, HeaderValue, Request};
use axum::middleware::Next;
use axum::response::Response;

use crate::state::AppState;

/// Canonical header name carrying the server's latest assigned write seq.
///
/// Reused from the existing convention in `routes/sync.rs` so clients have a
/// single header to look at across all endpoints.
pub const X_LATEST_SEQ: HeaderName = HeaderName::from_static("x-latest-seq");

/// Stamps every response with `X-Latest-Seq: <seq>`.
///
/// The seq is read from `AppState` *after* the handler runs, so the value
/// reflects any write the handler just committed. Clients use this as a
/// happens-before token to detect stale background-reload snapshots: a snapshot
/// at seq `S` includes every successful write whose response carried seq `<= S`.
///
/// Reads also get the header, which lets clients learn the current seq cheaply
/// without an extra round trip.
pub async fn add_latest_seq_header(
    State(state): State<AppState>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;
    let seq = state.latest_seq();
    if let Ok(value) = HeaderValue::from_str(&seq.to_string()) {
        response.headers_mut().insert(X_LATEST_SEQ, value);
    }
    response
}
