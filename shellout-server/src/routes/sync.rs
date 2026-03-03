use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::Response;
use axum::routing::{get, post};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::spiir;
use crate::state::AppState;

/// Sync route handlers.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/sync/push", post(push))
        .route("/api/v1/sync/pull", get(pull))
        .route("/api/v1/sync/baseline", get(baseline))
        .route("/api/v1/sync/spiir", post(spiir_sync))
}

#[derive(Deserialize)]
struct PushBody {
    device_id: String,
    seq: i64,
    changeset: String,
}

#[derive(Serialize)]
struct PushResponse {
    server_seq: i64,
}

/// Receives a changeset from a client and applies it to the server database.
async fn push(
    State(state): State<AppState>,
    Json(body): Json<PushBody>,
) -> Result<Json<PushResponse>, ApiError> {
    let changeset_bytes = STANDARD
        .decode(&body.changeset)
        .map_err(|e| ApiError::BadRequest(format!("Invalid base64 changeset: {}", e)))?;

    let server_seq = state.with_write_from_client(&body.device_id, body.seq, &changeset_bytes)?;

    Ok(Json(PushResponse { server_seq }))
}

#[derive(Deserialize)]
struct PullQuery {
    since: i64,
    device_id: String,
}

#[derive(Serialize)]
struct PullChangeset {
    seq: i64,
    origin_device: String,
    changeset: String,
}

#[derive(Serialize)]
struct PullResponse {
    changesets: Vec<PullChangeset>,
    latest_seq: i64,
}

/// Returns changesets recorded after a given sequence number, excluding
/// those originating from the requesting device.
async fn pull(
    State(state): State<AppState>,
    Query(query): Query<PullQuery>,
) -> Result<Json<PullResponse>, ApiError> {
    let conn = state.read_conn()?;

    let mut stmt = conn
        .prepare(
            "SELECT seq, origin_device, changeset FROM changeset_log \
             WHERE seq > ?1 AND origin_device != ?2 ORDER BY seq ASC",
        )
        .map_err(|e| {
            ApiError::Db(shellout_core::db::DbError::QueryFailed {
                message: format!("Failed to prepare pull query: {}", e),
            })
        })?;

    let changesets: Vec<PullChangeset> = stmt
        .query_map(rusqlite::params![query.since, query.device_id], |row| {
            let seq: i64 = row.get(0)?;
            let origin_device: String = row.get(1)?;
            let changeset_bytes: Vec<u8> = row.get(2)?;
            Ok(PullChangeset {
                seq,
                origin_device,
                changeset: STANDARD.encode(&changeset_bytes),
            })
        })
        .map_err(|e| {
            ApiError::Db(shellout_core::db::DbError::QueryFailed {
                message: format!("Failed to query changesets: {}", e),
            })
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| {
            ApiError::Db(shellout_core::db::DbError::QueryFailed {
                message: format!("Failed to read changeset row: {}", e),
            })
        })?;

    let latest_seq: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM changeset_log",
            [],
            |row| row.get(0),
        )
        .map_err(|e| {
            ApiError::Db(shellout_core::db::DbError::QueryFailed {
                message: format!("Failed to query latest seq: {}", e),
            })
        })?;

    Ok(Json(PullResponse {
        changesets,
        latest_seq,
    }))
}

/// Streams a full database snapshot for first-launch bootstrap.
///
/// Uses `VACUUM INTO` to create a consistent copy, then streams it
/// as `application/octet-stream`. The `X-Latest-Seq` header tells
/// the client where to start pulling from.
async fn baseline(State(state): State<AppState>) -> Result<Response, ApiError> {
    let tmp = tempfile::NamedTempFile::new().map_err(|e| {
        ApiError::Db(shellout_core::db::DbError::QueryFailed {
            message: format!("Failed to create temp file: {}", e),
        })
    })?;
    let tmp_path = tmp.path().to_string_lossy().to_string();

    // VACUUM INTO requires the write lock to get a consistent snapshot
    let latest_seq = {
        let conn = state.write_conn.lock().map_err(|e| {
            ApiError::Db(shellout_core::db::DbError::QueryFailed {
                message: format!("Failed to acquire write lock: {}", e),
            })
        })?;
        conn.execute(&format!("VACUUM INTO '{}'", tmp_path), [])
            .map_err(|e| {
                ApiError::Db(shellout_core::db::DbError::QueryFailed {
                    message: format!("VACUUM INTO failed: {}", e),
                })
            })?;
        let seq: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) FROM changeset_log",
                [],
                |row| row.get(0),
            )
            .map_err(|e| {
                ApiError::Db(shellout_core::db::DbError::QueryFailed {
                    message: format!("Failed to query latest seq: {}", e),
                })
            })?;
        seq
    };

    // Clear any inherited client sync identity from the copy so each
    // client that downloads the baseline generates its own device_id.
    {
        let copy_conn = rusqlite::Connection::open(&tmp_path).map_err(|e| {
            ApiError::Db(shellout_core::db::DbError::QueryFailed {
                message: format!("Failed to open baseline copy: {}", e),
            })
        })?;
        copy_conn
            .execute_batch("DELETE FROM sync_state WHERE key IN ('device_id', 'next_seq')")
            .map_err(|e| {
                ApiError::Db(shellout_core::db::DbError::QueryFailed {
                    message: format!("Failed to clear sync identity from baseline: {}", e),
                })
            })?;
    }

    let bytes = tokio::fs::read(&tmp_path).await.map_err(|e| {
        ApiError::Db(shellout_core::db::DbError::QueryFailed {
            message: format!("Failed to read baseline file: {}", e),
        })
    })?;

    Response::builder()
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"baseline.db\"",
        )
        .header("X-Latest-Seq", latest_seq.to_string())
        .body(Body::from(bytes))
        .map_err(|e| {
            ApiError::Db(shellout_core::db::DbError::QueryFailed {
                message: format!("Failed to build baseline response: {}", e),
            })
        })
}

#[derive(Serialize)]
struct SpiirResponse {
    imported: usize,
    skipped: usize,
}

/// Triggers a Spiir bank sync on the server, importing transactions into the database.
async fn spiir_sync(State(state): State<AppState>) -> Result<Json<SpiirResponse>, ApiError> {
    let (username, password) = state.spiir_credentials().ok_or_else(|| {
        ApiError::BadRequest("Spiir credentials not configured on server".to_string())
    })?;

    let json_data = spiir::sync_spiir(&username, &password)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Spiir sync failed: {}", e)))?;

    let (imported, skipped) =
        state.with_write(|conn| shellout_core::db::import_transactions(conn, &json_data))?;

    Ok(Json(SpiirResponse { imported, skipped }))
}
