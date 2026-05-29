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
mod tests;
