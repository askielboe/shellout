use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use color_eyre::Result;
use rusqlite::Connection;
use rusqlite::session::Session;
use tracing::{debug, error, info, warn};

pub use shellout_core::db::SYNCED_TABLES;

const DEBOUNCE_SECS: u64 = 2;

/// Manages changeset capture and sync via HTTP to the shellout-server.
pub struct SyncManager {
    db_path: PathBuf,
    device_id: String,
    server_url: String,
    api_key: String,
    changeset_tx: mpsc::Sender<Vec<u8>>,
    server_last_seq: Arc<Mutex<i64>>,
}

impl SyncManager {
    /// Creates a new SyncManager, spawning a background writer thread.
    pub fn new(db_path: PathBuf, server_url: String, api_key: String) -> Result<Self> {
        let conn = Connection::open(&db_path)?;
        let device_id = shellout_core::sync::load_or_create_device_id(&conn)
            .map_err(|e| color_eyre::eyre::eyre!("{e}"))?;
        let next_seq = shellout_core::sync::load_next_seq(&conn)
            .map_err(|e| color_eyre::eyre::eyre!("{e}"))?;
        let server_last_seq = load_server_last_seq(&conn)?;

        let (tx, rx) = mpsc::channel::<Vec<u8>>();

        let seq = Arc::new(Mutex::new(next_seq));
        let server_seq = Arc::new(Mutex::new(server_last_seq));
        let writer_seq = Arc::clone(&seq);
        let writer_device_id = device_id.clone();
        let writer_db_path = db_path.clone();
        let writer_server_url = server_url.clone();
        let writer_api_key = api_key.clone();

        thread::spawn(move || {
            background_writer(
                rx,
                writer_device_id,
                writer_db_path,
                writer_seq,
                writer_server_url,
                writer_api_key,
            );
        });

        info!(device_id = %device_id, "Sync manager initialized (HTTP)");

        Ok(Self {
            db_path,
            device_id,
            server_url,
            api_key,
            changeset_tx: tx,
            server_last_seq: server_seq,
        })
    }

    /// Sends a changeset (as raw bytes) to the background writer.
    pub fn record_changeset(&self, bytes: Vec<u8>) {
        if let Err(e) = self.changeset_tx.send(bytes) {
            error!("Failed to send changeset to writer: {}", e);
        }
    }

    /// Pulls and applies incoming changesets from the server. Returns count applied.
    pub fn apply_incoming(&self) -> Result<usize> {
        let conn = Connection::open(&self.db_path)?;
        let since = *self
            .server_last_seq
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        let client = reqwest::blocking::Client::new();
        let url = format!(
            "{}/api/v1/sync/pull?since={}&device_id={}",
            self.server_url, since, self.device_id
        );
        let resp = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .timeout(Duration::from_secs(30))
            .send()
            .map_err(|e| color_eyre::eyre::eyre!("Pull request failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(color_eyre::eyre::eyre!(
                "Pull returned status: {}",
                resp.status()
            ));
        }

        let body: serde_json::Value = resp
            .json()
            .map_err(|e| color_eyre::eyre::eyre!("Failed to parse pull response: {}", e))?;

        let changesets = body["changesets"]
            .as_array()
            .ok_or_else(|| color_eyre::eyre::eyre!("Invalid pull response: missing changesets"))?;

        let mut applied = 0;
        let mut last_seq = since;

        for cs in changesets {
            let seq = cs["seq"]
                .as_i64()
                .ok_or_else(|| color_eyre::eyre::eyre!("Missing seq in changeset"))?;
            let b64 = cs["changeset"]
                .as_str()
                .ok_or_else(|| color_eyre::eyre::eyre!("Missing changeset data"))?;
            let bytes = STANDARD
                .decode(b64)
                .map_err(|e| color_eyre::eyre::eyre!("Invalid base64 changeset: {}", e))?;

            debug!(seq, "Applying server changeset");
            match shellout_core::sync::apply_changeset(&conn, &bytes) {
                Ok(()) => {
                    last_seq = seq;
                    applied += 1;
                }
                Err(e) => {
                    warn!(seq, error = %e, "Failed to apply changeset, will retry next time");
                    break;
                }
            }
        }

        if last_seq > since {
            *self
                .server_last_seq
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = last_seq;
            save_server_last_seq(&conn, last_seq)?;
        }

        if applied > 0 {
            info!(count = applied, "Applied incoming server changesets");
        }

        Ok(applied)
    }

    /// Triggers a Spiir bank sync on the server, returning the import count.
    pub fn trigger_spiir_sync(&self) -> Result<usize> {
        let client = reqwest::blocking::Client::new();
        let url = format!("{}/api/v1/sync/spiir", self.server_url);
        let resp = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .timeout(Duration::from_secs(120))
            .send()
            .map_err(|e| color_eyre::eyre::eyre!("Spiir sync request failed: {}", e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().unwrap_or_default();
            return Err(color_eyre::eyre::eyre!(
                "Spiir sync failed ({}): {}",
                status,
                body
            ));
        }

        let body: serde_json::Value = resp
            .json()
            .map_err(|e| color_eyre::eyre::eyre!("Failed to parse Spiir response: {}", e))?;

        let imported = body["imported"].as_u64().unwrap_or(0) as usize;
        Ok(imported)
    }

    /// Captures a changeset from a session and sends it to the background writer.
    pub fn capture_session(session: &mut Session<'_>) -> Option<Vec<u8>> {
        if session.is_empty() {
            return None;
        }
        let mut output = Vec::new();
        match session.changeset_strm(&mut output) {
            Ok(()) if !output.is_empty() => Some(output),
            Ok(()) => None,
            Err(e) => {
                error!("Failed to capture changeset: {}", e);
                None
            }
        }
    }
}

/// Loads the server_last_seq from sync_state.
fn load_server_last_seq(conn: &Connection) -> Result<i64> {
    shellout_core::sync::ensure_sync_state_table(conn)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))?;
    let val: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = 'server_last_seq'",
            [],
            |row| row.get(0),
        )
        .ok();
    Ok(val.and_then(|s| s.parse().ok()).unwrap_or(0))
}

/// Saves the server_last_seq to sync_state.
fn save_server_last_seq(conn: &Connection, seq: i64) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('server_last_seq', ?1)",
        rusqlite::params![seq.to_string()],
    )?;
    Ok(())
}

/// Background thread that debounces and pushes changesets to the server.
fn background_writer(
    rx: mpsc::Receiver<Vec<u8>>,
    device_id: String,
    db_path: PathBuf,
    next_seq: Arc<Mutex<u64>>,
    server_url: String,
    api_key: String,
) {
    let debounce = Duration::from_secs(DEBOUNCE_SECS);
    let mut pending: VecDeque<Vec<u8>> = VecDeque::new();
    let client = reqwest::blocking::Client::new();

    loop {
        match rx.recv_timeout(debounce) {
            Ok(bytes) => {
                pending.push_back(bytes);
                while let Ok(more) = rx.try_recv() {
                    pending.push_back(more);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                flush_pending(
                    &mut pending,
                    &device_id,
                    &db_path,
                    &next_seq,
                    &client,
                    &server_url,
                    &api_key,
                );
                return;
            }
        }

        if !pending.is_empty() {
            flush_pending(
                &mut pending,
                &device_id,
                &db_path,
                &next_seq,
                &client,
                &server_url,
                &api_key,
            );
        }
    }
}

/// Pushes pending changesets to the server, removing only successfully sent items.
///
/// On a transient failure (non-2xx, non-409 response or network error), flushing
/// stops and unsent changesets remain in the queue for retry on the next cycle.
/// The sequence number is only persisted when it actually advances.
fn flush_pending(
    pending: &mut VecDeque<Vec<u8>>,
    device_id: &str,
    db_path: &std::path::Path,
    next_seq: &Arc<Mutex<u64>>,
    client: &reqwest::blocking::Client,
    server_url: &str,
    api_key: &str,
) {
    let mut seq = next_seq.lock().unwrap_or_else(|e| e.into_inner());
    let initial_seq = *seq;
    let url = format!("{}/api/v1/sync/push", server_url);

    let mut sent = 0usize;
    for bytes in pending.iter() {
        let b64 = STANDARD.encode(bytes);
        let payload = serde_json::json!({
            "device_id": device_id,
            "seq": *seq as i64,
            "changeset": b64,
        });

        match client
            .post(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .json(&payload)
            .timeout(Duration::from_secs(30))
            .send()
        {
            Ok(resp) if resp.status().is_success() || resp.status().as_u16() == 409 => {
                debug!(
                    seq = *seq,
                    bytes = bytes.len(),
                    "Pushed changeset to server"
                );
                *seq += 1;
                sent += 1;
            }
            Ok(resp) => {
                error!(
                    seq = *seq,
                    status = %resp.status(),
                    "Failed to push changeset, will retry"
                );
                // Stop flushing — remaining changesets will be retried next cycle
                break;
            }
            Err(e) => {
                error!(seq = *seq, "Push request failed: {}", e);
                break;
            }
        }
    }

    // Remove only the successfully sent items from the front
    pending.drain(..sent);

    // Persist sequence number only if it advanced
    if *seq > initial_seq {
        match Connection::open(db_path) {
            Ok(conn) => {
                if let Err(e) =
                    shellout_core::sync::save_next_seq(&conn, *seq).map_err(|e| e.to_string())
                {
                    error!("Failed to save next_seq: {}", e);
                }
            }
            Err(e) => {
                error!("Failed to open DB for seq persistence: {}", e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_synced_tables_not_empty() {
        assert!(!SYNCED_TABLES.is_empty());
    }

    #[test]
    fn test_synced_tables_includes_transactions() {
        assert!(SYNCED_TABLES.contains(&"transactions"));
    }

    #[test]
    fn test_synced_tables_excludes_settings() {
        assert!(!SYNCED_TABLES.contains(&"settings"));
    }

    #[test]
    fn test_capture_session_empty() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE foo(t TEXT PRIMARY KEY NOT NULL)")
            .unwrap();
        let mut session = Session::new(&db).unwrap();
        session.attach(None).unwrap();

        let result = SyncManager::capture_session(&mut session);
        assert!(result.is_none());
    }

    #[test]
    fn test_capture_session_with_changes() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE foo(t TEXT PRIMARY KEY NOT NULL)")
            .unwrap();
        let mut session = Session::new(&db).unwrap();
        session.attach(None).unwrap();

        db.execute("INSERT INTO foo (t) VALUES ('bar')", [])
            .unwrap();

        let result = SyncManager::capture_session(&mut session);
        assert!(result.is_some());
        assert!(!result.unwrap().is_empty());
    }

    #[test]
    fn test_capture_and_apply_changeset() {
        let source = Connection::open_in_memory().unwrap();
        source
            .execute_batch("CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT)")
            .unwrap();
        let mut session = Session::new(&source).unwrap();
        session.attach(None).unwrap();

        source
            .execute("INSERT INTO items (id, val) VALUES ('a', 'hello')", [])
            .unwrap();

        let bytes = SyncManager::capture_session(&mut session).expect("should produce changeset");

        let target = Connection::open_in_memory().unwrap();
        target
            .execute_batch("CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT)")
            .unwrap();

        shellout_core::sync::apply_changeset(&target, &bytes).unwrap();

        let val: String = target
            .query_row("SELECT val FROM items WHERE id = 'a'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(val, "hello");
    }

    #[test]
    fn test_capture_and_apply_update_changeset() {
        let source = Connection::open_in_memory().unwrap();
        source
            .execute_batch(
                "CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT);
                 INSERT INTO items (id, val) VALUES ('a', 'old');",
            )
            .unwrap();

        let mut session = Session::new(&source).unwrap();
        session.attach(None).unwrap();

        source
            .execute("UPDATE items SET val = 'new' WHERE id = 'a'", [])
            .unwrap();

        let bytes = SyncManager::capture_session(&mut session).expect("should produce changeset");

        let target = Connection::open_in_memory().unwrap();
        target
            .execute_batch(
                "CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT);
                 INSERT INTO items (id, val) VALUES ('a', 'old');",
            )
            .unwrap();

        shellout_core::sync::apply_changeset(&target, &bytes).unwrap();

        let val: String = target
            .query_row("SELECT val FROM items WHERE id = 'a'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(val, "new");
    }

    #[test]
    fn test_capture_and_apply_delete_changeset() {
        let source = Connection::open_in_memory().unwrap();
        source
            .execute_batch(
                "CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT);
                 INSERT INTO items (id, val) VALUES ('a', 'gone');",
            )
            .unwrap();

        let mut session = Session::new(&source).unwrap();
        session.attach(None).unwrap();

        source
            .execute("DELETE FROM items WHERE id = 'a'", [])
            .unwrap();

        let bytes = SyncManager::capture_session(&mut session).expect("should produce changeset");

        let target = Connection::open_in_memory().unwrap();
        target
            .execute_batch(
                "CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT);
                 INSERT INTO items (id, val) VALUES ('a', 'gone');",
            )
            .unwrap();

        shellout_core::sync::apply_changeset(&target, &bytes).unwrap();

        let count: i64 = target
            .query_row("SELECT COUNT(*) FROM items", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn test_server_last_seq_persistence() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            .unwrap();

        assert_eq!(load_server_last_seq(&conn).unwrap(), 0);
        save_server_last_seq(&conn, 42).unwrap();
        assert_eq!(load_server_last_seq(&conn).unwrap(), 42);
    }

    #[test]
    fn test_flush_pending_partial_failure_preserves_unsent() {
        // Set up a mock HTTP server that accepts the first request and rejects the second
        let mock_server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let addr = mock_server.server_addr().to_ip().unwrap();
        let server_url = format!("http://{}", addr);

        // Respond to first push with 200, second with 500
        let handle = {
            let server = mock_server;
            std::thread::spawn(move || {
                // First request: 200
                if let Ok(req) = server.recv() {
                    let resp = tiny_http::Response::from_string(r#"{"server_seq":1}"#)
                        .with_status_code(200)
                        .with_header(
                            tiny_http::Header::from_bytes(
                                &b"Content-Type"[..],
                                &b"application/json"[..],
                            )
                            .unwrap(),
                        );
                    let _ = req.respond(resp);
                }
                // Second request: 500
                if let Ok(req) = server.recv() {
                    let resp = tiny_http::Response::from_string(r#"{"error":"fail"}"#)
                        .with_status_code(500);
                    let _ = req.respond(resp);
                }
            })
        };

        let tmp = tempfile::NamedTempFile::new().unwrap();
        let conn = Connection::open(tmp.path()).unwrap();
        shellout_core::sync::ensure_sync_state_table(&conn).unwrap();
        shellout_core::sync::save_next_seq(&conn, 0).unwrap();
        drop(conn);

        let next_seq = Arc::new(Mutex::new(0u64));
        let client = reqwest::blocking::Client::new();
        let mut pending = VecDeque::from(vec![vec![1u8], vec![2u8], vec![3u8]]);

        flush_pending(
            &mut pending,
            "test-device",
            tmp.path(),
            &next_seq,
            &client,
            &server_url,
            "test-key",
        );

        handle.join().unwrap();

        // First item was sent (200), second failed (500), third never attempted
        assert_eq!(
            *next_seq.lock().unwrap_or_else(|e| e.into_inner()),
            1,
            "seq should advance by 1 (only first succeeded)"
        );
        assert_eq!(pending.len(), 2, "two items should remain in queue");
        assert_eq!(pending[0], vec![2u8], "failed item should be at front");
        assert_eq!(pending[1], vec![3u8], "unattempted item should follow");
    }

    #[test]
    fn test_flush_pending_all_success_drains_queue() {
        let mock_server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let addr = mock_server.server_addr().to_ip().unwrap();
        let server_url = format!("http://{}", addr);

        let handle = {
            let server = mock_server;
            std::thread::spawn(move || {
                for _ in 0..2 {
                    if let Ok(req) = server.recv() {
                        let resp = tiny_http::Response::from_string(r#"{"server_seq":1}"#)
                            .with_status_code(200)
                            .with_header(
                                tiny_http::Header::from_bytes(
                                    &b"Content-Type"[..],
                                    &b"application/json"[..],
                                )
                                .unwrap(),
                            );
                        let _ = req.respond(resp);
                    }
                }
            })
        };

        let tmp = tempfile::NamedTempFile::new().unwrap();
        let conn = Connection::open(tmp.path()).unwrap();
        shellout_core::sync::ensure_sync_state_table(&conn).unwrap();
        shellout_core::sync::save_next_seq(&conn, 0).unwrap();
        drop(conn);

        let next_seq = Arc::new(Mutex::new(0u64));
        let client = reqwest::blocking::Client::new();
        let mut pending = VecDeque::from(vec![vec![1u8], vec![2u8]]);

        flush_pending(
            &mut pending,
            "test-device",
            tmp.path(),
            &next_seq,
            &client,
            &server_url,
            "test-key",
        );

        handle.join().unwrap();

        assert_eq!(
            *next_seq.lock().unwrap_or_else(|e| e.into_inner()),
            2,
            "seq should advance by 2"
        );
        assert!(pending.is_empty(), "queue should be fully drained");
    }

    #[test]
    fn test_flush_pending_409_advances_seq() {
        let mock_server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let addr = mock_server.server_addr().to_ip().unwrap();
        let server_url = format!("http://{}", addr);

        let handle = {
            let server = mock_server;
            std::thread::spawn(move || {
                if let Ok(req) = server.recv() {
                    let resp = tiny_http::Response::from_string(r#"{"error":"conflict"}"#)
                        .with_status_code(409);
                    let _ = req.respond(resp);
                }
            })
        };

        let tmp = tempfile::NamedTempFile::new().unwrap();
        let conn = Connection::open(tmp.path()).unwrap();
        shellout_core::sync::ensure_sync_state_table(&conn).unwrap();
        shellout_core::sync::save_next_seq(&conn, 5).unwrap();
        drop(conn);

        let next_seq = Arc::new(Mutex::new(5u64));
        let client = reqwest::blocking::Client::new();
        let mut pending = VecDeque::from(vec![vec![1u8]]);

        flush_pending(
            &mut pending,
            "test-device",
            tmp.path(),
            &next_seq,
            &client,
            &server_url,
            "test-key",
        );

        handle.join().unwrap();

        assert_eq!(
            *next_seq.lock().unwrap_or_else(|e| e.into_inner()),
            6,
            "409 should still advance seq"
        );
        assert!(pending.is_empty(), "item should be drained on 409");
    }

    #[test]
    fn test_flush_pending_no_persist_on_total_failure() {
        let mock_server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let addr = mock_server.server_addr().to_ip().unwrap();
        let server_url = format!("http://{}", addr);

        let handle = {
            let server = mock_server;
            std::thread::spawn(move || {
                if let Ok(req) = server.recv() {
                    let resp = tiny_http::Response::from_string(r#"{"error":"fail"}"#)
                        .with_status_code(500);
                    let _ = req.respond(resp);
                }
            })
        };

        let tmp = tempfile::NamedTempFile::new().unwrap();
        let conn = Connection::open(tmp.path()).unwrap();
        shellout_core::sync::ensure_sync_state_table(&conn).unwrap();
        shellout_core::sync::save_next_seq(&conn, 3).unwrap();
        drop(conn);

        let next_seq = Arc::new(Mutex::new(3u64));
        let client = reqwest::blocking::Client::new();
        let mut pending = VecDeque::from(vec![vec![1u8]]);

        flush_pending(
            &mut pending,
            "test-device",
            tmp.path(),
            &next_seq,
            &client,
            &server_url,
            "test-key",
        );

        handle.join().unwrap();

        assert_eq!(
            *next_seq.lock().unwrap_or_else(|e| e.into_inner()),
            3,
            "seq should NOT advance on failure"
        );
        assert_eq!(pending.len(), 1, "item should remain in queue");

        // Verify persisted seq didn't change
        let conn = Connection::open(tmp.path()).unwrap();
        let persisted = shellout_core::sync::load_next_seq(&conn).unwrap();
        assert_eq!(
            persisted, 3,
            "persisted seq should not change on total failure"
        );
    }
}
