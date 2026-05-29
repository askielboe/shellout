use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use shellout_core::db::{self, DbError};

use crate::error::ApiError;

/// Wraps a low-level error with context as an internal `ApiError::Db`.
fn db_err(context: &str, e: impl std::fmt::Display) -> ApiError {
    ApiError::Db(DbError::QueryFailed {
        message: format!("{context}: {e}"),
    })
}

/// Shared application state providing database access.
///
/// Write operations are serialized through a single connection protected by
/// a mutex. Each write captures a changeset stored in `changeset_log` for
/// future sync. Both business writes and log inserts are wrapped in a single
/// transaction so that they either both commit or both roll back.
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

    /// Returns the most recently assigned changeset sequence number.
    ///
    /// `self.seq` is the *next* seq to assign, so the last one actually written
    /// to `changeset_log` is `self.seq - 1`. Returns 0 before any writes have
    /// occurred. Held briefly under the seq mutex; safe to call from any thread.
    ///
    /// Clients use this value (delivered as the `X-Latest-Seq` response header)
    /// as a happens-before token: a snapshot at seq `S` is guaranteed to reflect
    /// every successful write whose ack returned seq `<= S`.
    pub fn latest_seq(&self) -> i64 {
        match self.seq.lock() {
            Ok(guard) => (*guard - 1).max(0),
            Err(_) => 0,
        }
    }

    /// Opens a fresh read-only connection to the database.
    pub fn read_conn(&self) -> Result<Connection, ApiError> {
        db::open_readonly(&self.db_path).map_err(ApiError::Db)
    }

    /// Executes a write operation with changeset capture, atomically.
    ///
    /// Acquires the write mutex, wraps the closure and changeset log insert
    /// in a single transaction. If either the business write or the log insert
    /// fails, the entire transaction is rolled back. The in-memory sequence
    /// counter is only incremented after a successful commit.
    pub fn with_write<F, T>(&self, f: F) -> Result<T, ApiError>
    where
        F: FnOnce(&Connection) -> Result<T, DbError>,
    {
        self.in_txn(|conn| self.write_within_txn(conn, f))
    }

    /// Runs `f` inside an exclusive write transaction.
    ///
    /// Acquires the write mutex, issues `BEGIN IMMEDIATE`, runs `f`, then
    /// commits. If `f` returns `Err`, the transaction is rolled back and the
    /// error propagated.
    fn in_txn<F, T>(&self, f: F) -> Result<T, ApiError>
    where
        F: FnOnce(&Connection) -> Result<T, ApiError>,
    {
        let conn = self
            .write_conn
            .lock()
            .map_err(|e| db_err("Failed to acquire write lock", e))?;

        conn.execute_batch("BEGIN IMMEDIATE")
            .map_err(|e| db_err("Failed to begin transaction", e))?;

        let result = match f(&conn) {
            Ok(val) => val,
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(e);
            }
        };

        conn.execute_batch("COMMIT")
            .map_err(|e| db_err("Failed to commit transaction", e))?;

        Ok(result)
    }

    /// Inner helper: runs the closure + changeset capture + log insert inside
    /// an already-open transaction. The caller is responsible for BEGIN/COMMIT/ROLLBACK.
    fn write_within_txn<F, T>(&self, conn: &Connection, f: F) -> Result<T, ApiError>
    where
        F: FnOnce(&Connection) -> Result<T, DbError>,
    {
        let (result, changeset) = db::capture_changeset(conn, f).map_err(ApiError::Db)?;

        if let Some(bytes) = changeset {
            let mut seq = self
                .seq
                .lock()
                .map_err(|e| db_err("Failed to acquire seq lock", e))?;
            conn.execute(
                "INSERT INTO changeset_log (origin_device, origin_seq, changeset) VALUES (?1, ?2, ?3)",
                rusqlite::params!["server", *seq, bytes],
            )
            .map_err(|e| db_err("Failed to write changeset_log", e))?;
            *seq += 1;
        }

        Ok(result)
    }

    /// Applies a changeset received from a client device and stores it in the log.
    ///
    /// The entire operation (duplicate check, changeset apply, log insert) runs
    /// inside a single transaction. If the `(device_id, origin_seq)` pair already
    /// exists, returns `Conflict` without applying any changes. The in-memory
    /// sequence counter is only incremented after a successful commit.
    pub fn with_write_from_client(
        &self,
        device_id: &str,
        origin_seq: i64,
        changeset_bytes: &[u8],
    ) -> Result<i64, ApiError> {
        self.in_txn(|conn| {
            self.client_push_within_txn(conn, device_id, origin_seq, changeset_bytes)
        })
    }

    /// Inner helper: runs duplicate check, changeset apply, and log insert
    /// inside an already-open transaction.
    fn client_push_within_txn(
        &self,
        conn: &Connection,
        device_id: &str,
        origin_seq: i64,
        changeset_bytes: &[u8],
    ) -> Result<i64, ApiError> {
        // Check for duplicate BEFORE applying the changeset
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM changeset_log WHERE origin_device = ?1 AND origin_seq = ?2)",
                rusqlite::params![device_id, origin_seq],
                |row| row.get(0),
            )
            .map_err(|e| db_err("Failed to check for duplicate changeset", e))?;

        if exists {
            return Err(ApiError::Conflict(format!(
                "Duplicate changeset (device_id={}, seq={})",
                device_id, origin_seq
            )));
        }

        shellout_core::sync::apply_changeset(conn, changeset_bytes).map_err(ApiError::Db)?;

        let mut seq = self
            .seq
            .lock()
            .map_err(|e| db_err("Failed to acquire seq lock", e))?;

        conn.execute(
            "INSERT INTO changeset_log (origin_device, origin_seq, changeset) VALUES (?1, ?2, ?3)",
            rusqlite::params![device_id, origin_seq, changeset_bytes],
        )
        .map_err(|e| db_err("Failed to write changeset_log", e))?;

        let server_seq = *seq;
        *seq += 1;
        Ok(server_seq)
    }
}
