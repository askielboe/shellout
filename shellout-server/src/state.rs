use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use shellout_core::db::{self, DbError};

use crate::error::ApiError;

/// Shared application state providing database access.
///
/// Write operations are serialized through a single connection protected by
/// a mutex. Each write captures a changeset stored in `changeset_log` for
/// future sync.
#[derive(Clone)]
pub struct AppState {
    /// Path to the SQLite database file.
    pub db_path: String,
    /// Serialized write connection shared across handlers.
    pub write_conn: Arc<Mutex<Connection>>,
    /// Bearer token for API authentication.
    pub api_key: String,
    /// Monotonically increasing sequence for changeset log entries.
    seq: Arc<Mutex<i64>>,
    /// Optional Spiir credentials for bank sync.
    spiir_credentials: Option<(String, String)>,
}

impl AppState {
    /// Creates a new AppState, opening the database and initializing the schema.
    pub fn new(db_path: &str, api_key: &str) -> Result<Self, DbError> {
        Self::with_spiir(db_path, api_key, None)
    }

    /// Creates a new AppState with optional Spiir credentials.
    pub fn with_spiir(
        db_path: &str,
        api_key: &str,
        spiir_credentials: Option<(String, String)>,
    ) -> Result<Self, DbError> {
        let conn = db::open_readwrite(db_path)?;
        db::init_db(&conn)?;

        // Load the next sequence number from changeset_log
        let next_seq: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM changeset_log",
                [],
                |row| row.get(0),
            )
            .map_err(db::query_err)?;

        Ok(Self {
            db_path: db_path.to_string(),
            write_conn: Arc::new(Mutex::new(conn)),
            api_key: api_key.to_string(),
            seq: Arc::new(Mutex::new(next_seq)),
            spiir_credentials,
        })
    }

    /// Returns Spiir credentials if configured.
    pub fn spiir_credentials(&self) -> Option<(String, String)> {
        self.spiir_credentials.clone()
    }

    /// Opens a fresh read-only connection to the database.
    pub fn read_conn(&self) -> Result<Connection, ApiError> {
        db::open_readonly(&self.db_path).map_err(ApiError::Db)
    }

    /// Executes a write operation with changeset capture.
    ///
    /// Acquires the write mutex, runs the closure inside
    /// `capture_changeset`, and stores any resulting changeset in
    /// `changeset_log` with `origin_device = "server"`.
    pub fn with_write<F, T>(&self, f: F) -> Result<T, ApiError>
    where
        F: FnOnce(&Connection) -> Result<T, DbError>,
    {
        let conn = self.write_conn.lock().map_err(|e| {
            ApiError::Db(DbError::QueryFailed {
                message: format!("Failed to acquire write lock: {}", e),
            })
        })?;

        let (result, changeset) = db::capture_changeset(&conn, f).map_err(ApiError::Db)?;

        if let Some(bytes) = changeset {
            let mut seq = self.seq.lock().map_err(|e| {
                ApiError::Db(DbError::QueryFailed {
                    message: format!("Failed to acquire seq lock: {}", e),
                })
            })?;
            conn.execute(
                "INSERT INTO changeset_log (origin_device, origin_seq, changeset) VALUES (?1, ?2, ?3)",
                rusqlite::params!["server", *seq, bytes],
            )
            .map_err(|e| {
                ApiError::Db(DbError::QueryFailed {
                    message: format!("Failed to write changeset_log: {}", e),
                })
            })?;
            *seq += 1;
        }

        Ok(result)
    }

    /// Applies a changeset received from a client device and stores it in the log.
    ///
    /// Returns the server-assigned sequence number. Returns `Conflict` if the
    /// `(device_id, origin_seq)` pair already exists.
    pub fn with_write_from_client(
        &self,
        device_id: &str,
        origin_seq: i64,
        changeset_bytes: &[u8],
    ) -> Result<i64, ApiError> {
        let conn = self.write_conn.lock().map_err(|e| {
            ApiError::Db(DbError::QueryFailed {
                message: format!("Failed to acquire write lock: {}", e),
            })
        })?;

        shellout_core::sync::apply_changeset(&conn, changeset_bytes).map_err(ApiError::Db)?;

        let mut seq = self.seq.lock().map_err(|e| {
            ApiError::Db(DbError::QueryFailed {
                message: format!("Failed to acquire seq lock: {}", e),
            })
        })?;

        conn.execute(
            "INSERT INTO changeset_log (origin_device, origin_seq, changeset) VALUES (?1, ?2, ?3)",
            rusqlite::params![device_id, origin_seq, changeset_bytes],
        )
        .map_err(|e| {
            if let rusqlite::Error::SqliteFailure(err, _) = &e {
                if err.code == rusqlite::ErrorCode::ConstraintViolation {
                    return ApiError::Conflict(format!(
                        "Duplicate changeset (device_id={}, seq={})",
                        device_id, origin_seq
                    ));
                }
            }
            ApiError::Db(DbError::QueryFailed {
                message: format!("Failed to write changeset_log: {}", e),
            })
        })?;

        let server_seq = *seq;
        *seq += 1;
        Ok(server_seq)
    }
}
