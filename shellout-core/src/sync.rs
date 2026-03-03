use rusqlite::Connection;
use rusqlite::session::ConflictAction;

use crate::db::{DbError, query_err};

/// Ensures the sync_state table exists (may not if DB was created externally).
pub fn ensure_sync_state_table(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
    )
    .map_err(query_err)?;
    Ok(())
}

/// Applies a binary changeset to the database using REPLACE conflict resolution.
pub fn apply_changeset(conn: &Connection, bytes: &[u8]) -> Result<(), DbError> {
    let mut input = bytes;
    conn.apply_strm(
        &mut input,
        None::<fn(&str) -> bool>,
        |conflict_type, _item| match conflict_type {
            rusqlite::session::ConflictType::SQLITE_CHANGESET_CONFLICT
            | rusqlite::session::ConflictType::SQLITE_CHANGESET_DATA => {
                ConflictAction::SQLITE_CHANGESET_REPLACE
            }
            _ => ConflictAction::SQLITE_CHANGESET_OMIT,
        },
    )
    .map_err(query_err)?;
    Ok(())
}

/// Loads device_id from the sync_state table, generating one if absent.
pub fn load_or_create_device_id(conn: &Connection) -> Result<String, DbError> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = 'device_id'",
            [],
            |row| row.get(0),
        )
        .ok();

    if let Some(id) = existing {
        return Ok(id);
    }

    let id = uuid_v4()?;
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES ('device_id', ?1)",
        [&id],
    )
    .map_err(query_err)?;
    Ok(id)
}

/// Loads the next sequence number for this device.
pub fn load_next_seq(conn: &Connection) -> Result<u64, DbError> {
    let val: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = 'next_seq'",
            [],
            |row| row.get(0),
        )
        .ok();

    Ok(val.and_then(|s| s.parse().ok()).unwrap_or(1))
}

/// Saves the next sequence number.
pub fn save_next_seq(conn: &Connection, seq: u64) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('next_seq', ?1)",
        [seq.to_string()],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Writes a specific device ID to the sync_state table.
///
/// Used by iOS to persist a per-install device ID (from UserDefaults) into
/// the database, so the Rust layer and server see a stable identity even
/// after baseline re-downloads.
pub fn save_device_id(conn: &Connection, device_id: &str) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('device_id', ?1)",
        [device_id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Generates a UUID v4 using cryptographically secure random bytes.
fn uuid_v4() -> Result<String, DbError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| DbError::QueryFailed {
        message: format!("Failed to generate random bytes: {}", e),
    })?;

    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uuid_v4_format() {
        let id = uuid_v4().unwrap();
        assert_eq!(id.len(), 36);
        assert_eq!(id.chars().filter(|c| *c == '-').count(), 4);
    }

    #[test]
    fn test_uuid_v4_version_and_variant() {
        let id = uuid_v4().unwrap();
        let parts: Vec<&str> = id.split('-').collect();
        assert_eq!(parts[2].chars().next().unwrap(), '4');
        let variant_char = parts[3].chars().next().unwrap();
        assert!(
            "89ab".contains(variant_char),
            "variant char was '{}'",
            variant_char
        );
    }

    #[test]
    fn test_uuid_v4_unique() {
        let id1 = uuid_v4().unwrap();
        let id2 = uuid_v4().unwrap();
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_device_id_persistence() {
        let conn = Connection::open_in_memory().unwrap();
        ensure_sync_state_table(&conn).unwrap();

        let id1 = load_or_create_device_id(&conn).unwrap();
        let id2 = load_or_create_device_id(&conn).unwrap();
        assert_eq!(id1, id2);
    }

    #[test]
    fn test_seq_persistence() {
        let conn = Connection::open_in_memory().unwrap();
        ensure_sync_state_table(&conn).unwrap();

        assert_eq!(load_next_seq(&conn).unwrap(), 1);
        save_next_seq(&conn, 42).unwrap();
        assert_eq!(load_next_seq(&conn).unwrap(), 42);
    }

    #[test]
    fn test_apply_changeset_roundtrip() {
        use rusqlite::session::Session;

        // Source: capture a changeset
        let source = Connection::open_in_memory().unwrap();
        source
            .execute_batch("CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT)")
            .unwrap();
        let mut session = Session::new(&source).unwrap();
        session.attach(None).unwrap();
        source
            .execute("INSERT INTO items (id, val) VALUES ('a', 'hello')", [])
            .unwrap();
        let mut output = Vec::new();
        session.changeset_strm(&mut output).unwrap();

        // Target: apply the changeset
        let target = Connection::open_in_memory().unwrap();
        target
            .execute_batch("CREATE TABLE items(id TEXT PRIMARY KEY NOT NULL, val TEXT)")
            .unwrap();
        apply_changeset(&target, &output).unwrap();

        let val: String = target
            .query_row("SELECT val FROM items WHERE id = 'a'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(val, "hello");
    }

    #[test]
    fn test_clear_sync_identity() {
        // Use a temp file DB so we can exercise the FFI-exported
        // clear_sync_identity(db_path) function directly.
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db").to_str().unwrap().to_string();
        let conn = Connection::open(&db_path).unwrap();
        ensure_sync_state_table(&conn).unwrap();

        // Set up device_id, next_seq, and server_last_seq
        let device_id = load_or_create_device_id(&conn).unwrap();
        assert!(!device_id.is_empty());
        save_next_seq(&conn, 5).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('server_last_seq', '10')",
            [],
        )
        .unwrap();

        // Close the connection so the FFI function can open its own
        drop(conn);

        // Clear identity using the actual FFI function
        crate::db::clear_sync_identity(db_path.clone()).unwrap();

        // Reopen to verify results
        let conn = Connection::open(&db_path).unwrap();

        // device_id should be regenerated (different from original)
        let new_id = load_or_create_device_id(&conn).unwrap();
        assert_ne!(new_id, device_id);

        // next_seq should be back to default (1)
        assert_eq!(load_next_seq(&conn).unwrap(), 1);

        // server_last_seq should be preserved
        let server_seq: String = conn
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'server_last_seq'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(server_seq, "10");
    }

    #[test]
    fn test_save_device_id() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db").to_str().unwrap().to_string();
        let conn = Connection::open(&db_path).unwrap();
        ensure_sync_state_table(&conn).unwrap();

        // Create an initial device_id
        let original = load_or_create_device_id(&conn).unwrap();
        drop(conn);

        // Overwrite via the FFI function
        let custom_id = "custom-persistent-id".to_string();
        crate::db::save_device_id(db_path.clone(), custom_id.clone()).unwrap();

        // Verify it stuck
        let conn = Connection::open(&db_path).unwrap();
        let loaded = load_or_create_device_id(&conn).unwrap();
        assert_eq!(loaded, custom_id);
        assert_ne!(loaded, original);
    }
}
