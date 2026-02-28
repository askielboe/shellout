use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use color_eyre::Result;
use rusqlite::Connection;
use rusqlite::session::{ConflictAction, ConflictType, Session};
use tracing::{debug, error, info, warn};

use super::protocol;

const DEBOUNCE_SECS: u64 = 2;

/// Tables tracked by the session extension for sync.
pub const SYNCED_TABLES: &[&str] = &[
    "transactions",
    "budget_allowances",
    "scheduled_transactions",
    "schedule_matches",
    "category_targets",
    "category_order",
    "hidden_categories",
    "ignored_categories",
    "inflow_categories",
    "archived_accounts",
    "account_order",
    "folded_headers",
    "ignored_recurring_suggestions",
];

/// Manages changeset capture and sync via iCloud Drive.
pub struct SyncManager {
    db_path: PathBuf,
    device_id: String,
    icloud_sync_dir: PathBuf,
    changeset_tx: mpsc::Sender<Vec<u8>>,
    next_seq: Arc<Mutex<u64>>,
}

impl SyncManager {
    /// Creates a new SyncManager, spawning a background writer thread.
    pub fn new(db_path: PathBuf) -> Result<Self> {
        let conn = Connection::open(&db_path)?;
        let device_id = protocol::load_or_create_device_id(&conn)?;
        let next_seq = protocol::load_next_seq(&conn)?;
        let icloud_sync_dir = protocol::icloud_sync_dir()?;

        protocol::ensure_sync_dirs(&icloud_sync_dir, &device_id)?;

        let (tx, rx) = mpsc::channel::<Vec<u8>>();

        let seq = Arc::new(Mutex::new(next_seq));
        let writer_seq = Arc::clone(&seq);
        let writer_dir = icloud_sync_dir.clone();
        let writer_device_id = device_id.clone();
        let writer_db_path = db_path.clone();

        thread::spawn(move || {
            background_writer(rx, writer_dir, writer_device_id, writer_db_path, writer_seq);
        });

        info!(device_id = %device_id, "Sync manager initialized");

        Ok(Self {
            db_path,
            device_id,
            icloud_sync_dir,
            changeset_tx: tx,
            next_seq: seq,
        })
    }

    /// Sends a changeset (as raw bytes) to the background writer.
    pub fn record_changeset(&self, bytes: Vec<u8>) {
        if let Err(e) = self.changeset_tx.send(bytes) {
            error!("Failed to send changeset to writer: {}", e);
        }
    }

    /// Returns a reference to the iCloud sync directory path.
    pub fn icloud_sync_dir(&self) -> &Path {
        &self.icloud_sync_dir
    }

    /// Applies incoming changesets from peer devices. Returns count of applied changesets.
    pub fn apply_incoming(&self) -> Result<usize> {
        let conn = Connection::open(&self.db_path)?;
        let peers = protocol::read_peer_dirs(&self.icloud_sync_dir, &self.device_id)?;

        let mut applied = 0;
        for peer_id in peers {
            let last_applied = protocol::load_last_applied(&conn, &peer_id)?;
            let changesets =
                protocol::read_new_changesets(&self.icloud_sync_dir, &peer_id, last_applied)?;

            for (seq, bytes) in changesets {
                debug!(peer = %peer_id, seq, "Applying changeset");
                let mut input = bytes.as_slice();
                match conn.apply_strm(
                    &mut input,
                    None::<fn(&str) -> bool>,
                    |conflict_type, _item| match conflict_type {
                        ConflictType::SQLITE_CHANGESET_CONFLICT
                        | ConflictType::SQLITE_CHANGESET_DATA => {
                            ConflictAction::SQLITE_CHANGESET_REPLACE
                        }
                        _ => ConflictAction::SQLITE_CHANGESET_OMIT,
                    },
                ) {
                    Ok(()) => {
                        protocol::save_last_applied(&conn, &peer_id, seq)?;
                        applied += 1;
                    }
                    Err(e) => {
                        warn!(peer = %peer_id, seq, error = %e, "Failed to apply changeset, will retry next time");
                        break;
                    }
                }
            }
        }

        if applied > 0 {
            info!(count = applied, "Applied incoming changesets");
        }

        Ok(applied)
    }

    /// Captures a changeset from a session and sends it to the background writer.
    /// Returns the changeset bytes for the caller to send.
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

    /// Writes a baseline snapshot of the database and prunes old changesets.
    pub fn write_baseline(&self) -> Result<()> {
        protocol::write_baseline(&self.db_path, &self.icloud_sync_dir)?;
        let seq = *self.next_seq.lock().unwrap();
        let baseline_seq = seq.saturating_sub(1);
        protocol::write_baseline_seq(&self.icloud_sync_dir, baseline_seq)?;

        // Prune changesets that are now baked into the baseline
        match protocol::prune_changesets(&self.icloud_sync_dir, &self.device_id, baseline_seq) {
            Ok(0) => {}
            Ok(n) => info!(count = n, "Pruned old changesets"),
            Err(e) => warn!("Failed to prune changesets: {}", e),
        }

        info!("Wrote baseline snapshot");
        Ok(())
    }
}

/// Background thread that debounces and writes changesets to iCloud Drive.
fn background_writer(
    rx: mpsc::Receiver<Vec<u8>>,
    sync_dir: PathBuf,
    device_id: String,
    db_path: PathBuf,
    next_seq: Arc<Mutex<u64>>,
) {
    let debounce = Duration::from_secs(DEBOUNCE_SECS);
    let mut pending: Vec<Vec<u8>> = Vec::new();

    loop {
        match rx.recv_timeout(debounce) {
            Ok(bytes) => {
                pending.push(bytes);
                // Drain any additional pending messages
                while let Ok(more) = rx.try_recv() {
                    pending.push(more);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Debounce expired, flush pending
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                // Channel closed, flush remaining and exit
                flush_pending(&pending, &sync_dir, &device_id, &db_path, &next_seq);
                return;
            }
        }

        if !pending.is_empty() {
            flush_pending(&pending, &sync_dir, &device_id, &db_path, &next_seq);
            pending.clear();
        }
    }
}

/// Writes all pending changesets as individual numbered files.
fn flush_pending(
    pending: &[Vec<u8>],
    sync_dir: &Path,
    device_id: &str,
    db_path: &Path,
    next_seq: &Arc<Mutex<u64>>,
) {
    let mut seq = next_seq.lock().unwrap();

    for bytes in pending {
        if let Err(e) = protocol::write_changeset(sync_dir, device_id, *seq, bytes) {
            error!(seq = *seq, "Failed to write changeset: {}", e);
            continue;
        }
        debug!(seq = *seq, bytes = bytes.len(), "Wrote changeset");
        *seq += 1;
    }

    // Persist the sequence number
    match Connection::open(db_path) {
        Ok(conn) => {
            if let Err(e) = protocol::save_next_seq(&conn, *seq) {
                error!("Failed to save next_seq: {}", e);
            }
        }
        Err(e) => {
            error!("Failed to open DB for seq persistence: {}", e);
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
        // Source DB: capture a changeset from an insert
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

        // Target DB: apply the changeset
        let target = Connection::open_in_memory().unwrap();
        target
            .execute_batch("CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT)")
            .unwrap();

        let mut input = bytes.as_slice();
        target
            .apply_strm(
                &mut input,
                None::<fn(&str) -> bool>,
                |_conflict_type, _item| ConflictAction::SQLITE_CHANGESET_REPLACE,
            )
            .unwrap();

        let val: String = target
            .query_row("SELECT val FROM items WHERE id = 'a'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(val, "hello");
    }

    #[test]
    fn test_capture_and_apply_update_changeset() {
        // Source DB with existing data
        let source = Connection::open_in_memory().unwrap();
        source
            .execute_batch(
                "CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT);
                 INSERT INTO items (id, val) VALUES ('a', 'old');",
            )
            .unwrap();

        // Start session, then update
        let mut session = Session::new(&source).unwrap();
        session.attach(None).unwrap();

        source
            .execute("UPDATE items SET val = 'new' WHERE id = 'a'", [])
            .unwrap();

        let bytes = SyncManager::capture_session(&mut session).expect("should produce changeset");

        // Target DB with same initial data
        let target = Connection::open_in_memory().unwrap();
        target
            .execute_batch(
                "CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT);
                 INSERT INTO items (id, val) VALUES ('a', 'old');",
            )
            .unwrap();

        let mut input = bytes.as_slice();
        target
            .apply_strm(
                &mut input,
                None::<fn(&str) -> bool>,
                |_conflict_type, _item| ConflictAction::SQLITE_CHANGESET_REPLACE,
            )
            .unwrap();

        let val: String = target
            .query_row("SELECT val FROM items WHERE id = 'a'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(val, "new");
    }

    #[test]
    fn test_capture_and_apply_delete_changeset() {
        // Source DB with existing data
        let source = Connection::open_in_memory().unwrap();
        source
            .execute_batch(
                "CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT);
                 INSERT INTO items (id, val) VALUES ('a', 'gone');",
            )
            .unwrap();

        // Start session, then delete
        let mut session = Session::new(&source).unwrap();
        session.attach(None).unwrap();

        source
            .execute("DELETE FROM items WHERE id = 'a'", [])
            .unwrap();

        let bytes = SyncManager::capture_session(&mut session).expect("should produce changeset");

        // Target DB with same initial data
        let target = Connection::open_in_memory().unwrap();
        target
            .execute_batch(
                "CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT);
                 INSERT INTO items (id, val) VALUES ('a', 'gone');",
            )
            .unwrap();

        let mut input = bytes.as_slice();
        target
            .apply_strm(
                &mut input,
                None::<fn(&str) -> bool>,
                |_conflict_type, _item| ConflictAction::SQLITE_CHANGESET_REPLACE,
            )
            .unwrap();

        let count: i64 = target
            .query_row("SELECT COUNT(*) FROM items", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}
