use std::fs;
use std::path::{Path, PathBuf};

use color_eyre::{Result, eyre::eyre};
use rusqlite::Connection;

const INITIAL_SEQ: u64 = 1;

/// Returns the iCloud Drive sync directory for Shellout.
///
/// Uses the app's iCloud container (`iCloud.com.shellout.ShelloutBudget`) which is
/// shared between the macOS TUI and iOS app. On macOS this maps to
/// `~/Library/Mobile Documents/iCloud~com~shellout~ShelloutBudget/Documents/sync`.
pub fn icloud_sync_dir() -> Result<PathBuf> {
    let home = std::env::var("HOME").map_err(|_| eyre!("HOME not set"))?;
    Ok(PathBuf::from(home).join(
        "Library/Mobile Documents/iCloud~com~shellout~ShelloutBudget/Documents/sync",
    ))
}

/// Ensures the sync directory structure exists for a device.
pub fn ensure_sync_dirs(sync_dir: &Path, device_id: &str) -> Result<()> {
    fs::create_dir_all(sync_dir.join(device_id))?;
    Ok(())
}

/// Writes a changeset file to the device's sync directory.
pub fn write_changeset(sync_dir: &Path, device_id: &str, seq: u64, bytes: &[u8]) -> Result<()> {
    let device_dir = sync_dir.join(device_id);
    let filename = format!("{:010}.changeset", seq);
    fs::write(device_dir.join(&filename), bytes)?;
    Ok(())
}

/// Reads unprocessed changesets from a peer device, returning (seq, bytes) pairs.
pub fn read_new_changesets(
    sync_dir: &Path,
    peer_id: &str,
    after_seq: u64,
) -> Result<Vec<(u64, Vec<u8>)>> {
    let peer_dir = sync_dir.join(peer_id);
    if !peer_dir.is_dir() {
        return Ok(Vec::new());
    }

    let mut entries: Vec<(u64, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&peer_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if let Some(seq_str) = name_str.strip_suffix(".changeset") {
            if let Ok(seq) = seq_str.parse::<u64>() {
                if seq > after_seq {
                    entries.push((seq, entry.path()));
                }
            }
        }
    }
    entries.sort_by_key(|(seq, _)| *seq);

    let mut result = Vec::new();
    for (seq, path) in entries {
        let bytes = fs::read(&path)?;
        result.push((seq, bytes));
    }
    Ok(result)
}

/// Lists peer device directories in the sync dir, excluding our own device_id.
pub fn read_peer_dirs(sync_dir: &Path, own_device_id: &str) -> Result<Vec<String>> {
    if !sync_dir.is_dir() {
        return Ok(Vec::new());
    }

    let mut peers = Vec::new();
    for entry in fs::read_dir(sync_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name != own_device_id && !name.starts_with('.') {
            peers.push(name);
        }
    }
    Ok(peers)
}

/// Writes a full database baseline via VACUUM INTO.
pub fn write_baseline(db_path: &Path, sync_dir: &Path) -> Result<()> {
    fs::create_dir_all(sync_dir)?;
    let baseline_path = sync_dir.join("baseline.db");
    if baseline_path.exists() {
        fs::remove_file(&baseline_path)?;
    }
    let conn = Connection::open(db_path)?;
    let escaped = baseline_path.display().to_string().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{}'", escaped))?;
    Ok(())
}

/// Writes the baseline sequence number.
pub fn write_baseline_seq(sync_dir: &Path, seq: u64) -> Result<()> {
    fs::write(sync_dir.join("baseline_seq"), seq.to_string())?;
    Ok(())
}

/// Removes changeset files with sequence number <= `up_to_seq` from the device directory.
pub fn prune_changesets(sync_dir: &Path, device_id: &str, up_to_seq: u64) -> Result<usize> {
    let device_dir = sync_dir.join(device_id);
    if !device_dir.is_dir() {
        return Ok(0);
    }

    let mut pruned = 0;
    for entry in fs::read_dir(&device_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if let Some(seq_str) = name_str.strip_suffix(".changeset") {
            if let Ok(seq) = seq_str.parse::<u64>() {
                if seq <= up_to_seq {
                    fs::remove_file(entry.path())?;
                    pruned += 1;
                }
            }
        }
    }
    Ok(pruned)
}

/// Loads device_id from the sync_state table, generating one if absent.
pub fn load_or_create_device_id(conn: &Connection) -> Result<String> {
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

    let id = uuid_v4();
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES ('device_id', ?1)",
        [&id],
    )?;
    Ok(id)
}

/// Loads the next sequence number for this device.
pub fn load_next_seq(conn: &Connection) -> Result<u64> {
    let val: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = 'next_seq'",
            [],
            |row| row.get(0),
        )
        .ok();

    Ok(val.and_then(|s| s.parse().ok()).unwrap_or(INITIAL_SEQ))
}

/// Saves the next sequence number.
pub fn save_next_seq(conn: &Connection, seq: u64) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('next_seq', ?1)",
        [seq.to_string()],
    )?;
    Ok(())
}

/// Loads the last-applied sequence for a peer device.
pub fn load_last_applied(conn: &Connection, peer_id: &str) -> Result<u64> {
    let key = format!("{}_last_applied", peer_id);
    let val: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [&key],
            |row| row.get(0),
        )
        .ok();

    Ok(val.and_then(|s| s.parse().ok()).unwrap_or(0))
}

/// Saves the last-applied sequence for a peer device.
pub fn save_last_applied(conn: &Connection, peer_id: &str, seq: u64) -> Result<()> {
    let key = format!("{}_last_applied", peer_id);
    conn.execute(
        "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2)",
        rusqlite::params![key, seq.to_string()],
    )?;
    Ok(())
}

/// Generates a UUID v4 using cryptographically secure random bytes.
fn uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("getrandom failed");

    // Set version (4) and variant (RFC 4122) bits
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    format!(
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
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_uuid_v4_format() {
        let id = uuid_v4();
        assert_eq!(id.len(), 36);
        assert_eq!(id.chars().filter(|c| *c == '-').count(), 4);
    }

    #[test]
    fn test_uuid_v4_version_and_variant() {
        let id = uuid_v4();
        let parts: Vec<&str> = id.split('-').collect();
        // Version nibble (first char of 3rd group) should be '4'
        assert_eq!(parts[2].chars().next().unwrap(), '4');
        // Variant nibble (first char of 4th group) should be 8, 9, a, or b
        let variant_char = parts[3].chars().next().unwrap();
        assert!(
            "89ab".contains(variant_char),
            "variant char was '{}'",
            variant_char
        );
    }

    #[test]
    fn test_uuid_v4_unique() {
        let id1 = uuid_v4();
        let id2 = uuid_v4();
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_write_and_read_changesets() {
        let dir = TempDir::new().unwrap();
        let sync_dir = dir.path();
        let device_id = "test-device";

        ensure_sync_dirs(sync_dir, device_id).unwrap();
        write_changeset(sync_dir, device_id, 1, b"changeset-1").unwrap();
        write_changeset(sync_dir, device_id, 2, b"changeset-2").unwrap();

        let changesets = read_new_changesets(sync_dir, device_id, 0).unwrap();
        assert_eq!(changesets.len(), 2);
        assert_eq!(changesets[0].0, 1);
        assert_eq!(changesets[0].1, b"changeset-1");
        assert_eq!(changesets[1].0, 2);
        assert_eq!(changesets[1].1, b"changeset-2");

        let after_1 = read_new_changesets(sync_dir, device_id, 1).unwrap();
        assert_eq!(after_1.len(), 1);
        assert_eq!(after_1[0].0, 2);
    }

    #[test]
    fn test_read_changesets_empty_dir() {
        let dir = TempDir::new().unwrap();
        let result = read_new_changesets(dir.path(), "nonexistent", 0).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_read_peer_dirs() {
        let dir = TempDir::new().unwrap();
        let sync_dir = dir.path();

        fs::create_dir(sync_dir.join("device-a")).unwrap();
        fs::create_dir(sync_dir.join("device-b")).unwrap();
        fs::write(sync_dir.join("baseline.db"), b"").unwrap();

        let peers = read_peer_dirs(sync_dir, "device-a").unwrap();
        assert_eq!(peers, vec!["device-b"]);
    }

    #[test]
    fn test_read_peer_dirs_nonexistent() {
        let result = read_peer_dirs(Path::new("/nonexistent/path"), "me").unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_device_id_persistence() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch("CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            .unwrap();

        let id1 = load_or_create_device_id(&conn).unwrap();
        let id2 = load_or_create_device_id(&conn).unwrap();
        assert_eq!(id1, id2);
    }

    #[test]
    fn test_seq_persistence() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch("CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            .unwrap();

        assert_eq!(load_next_seq(&conn).unwrap(), 1);
        save_next_seq(&conn, 42).unwrap();
        assert_eq!(load_next_seq(&conn).unwrap(), 42);
    }

    #[test]
    fn test_last_applied_persistence() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch("CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            .unwrap();

        assert_eq!(load_last_applied(&conn, "peer-1").unwrap(), 0);
        save_last_applied(&conn, "peer-1", 5).unwrap();
        assert_eq!(load_last_applied(&conn, "peer-1").unwrap(), 5);
    }

    #[test]
    fn test_prune_changesets() {
        let dir = TempDir::new().unwrap();
        let sync_dir = dir.path();
        let device_id = "test-device";

        ensure_sync_dirs(sync_dir, device_id).unwrap();
        write_changeset(sync_dir, device_id, 1, b"cs-1").unwrap();
        write_changeset(sync_dir, device_id, 2, b"cs-2").unwrap();
        write_changeset(sync_dir, device_id, 3, b"cs-3").unwrap();
        write_changeset(sync_dir, device_id, 5, b"cs-5").unwrap();

        // Prune up to seq 2
        let pruned = prune_changesets(sync_dir, device_id, 2).unwrap();
        assert_eq!(pruned, 2);

        // Only seq 3 and 5 should remain
        let remaining = read_new_changesets(sync_dir, device_id, 0).unwrap();
        assert_eq!(remaining.len(), 2);
        assert_eq!(remaining[0].0, 3);
        assert_eq!(remaining[1].0, 5);
    }

    #[test]
    fn test_prune_changesets_nonexistent_dir() {
        let result = prune_changesets(Path::new("/nonexistent"), "device", 10).unwrap();
        assert_eq!(result, 0);
    }

    #[test]
    fn test_write_baseline_seq() {
        let dir = TempDir::new().unwrap();
        write_baseline_seq(dir.path(), 42).unwrap();
        let content = fs::read_to_string(dir.path().join("baseline_seq")).unwrap();
        assert_eq!(content, "42");
    }

    #[test]
    fn test_write_baseline_creates_copy() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("source.db");
        let sync_dir = dir.path().join("sync");

        // Create a source database with some data
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE items(id TEXT PRIMARY KEY, val TEXT);
             INSERT INTO items VALUES ('a', 'hello');",
        )
        .unwrap();
        drop(conn);

        write_baseline(&db_path, &sync_dir).unwrap();

        // Verify baseline.db exists and contains the data
        let baseline_path = sync_dir.join("baseline.db");
        assert!(baseline_path.exists());

        let baseline_conn = Connection::open(&baseline_path).unwrap();
        let val: String = baseline_conn
            .query_row("SELECT val FROM items WHERE id = 'a'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(val, "hello");
    }

    #[test]
    fn test_write_baseline_overwrites_existing() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("source.db");
        let sync_dir = dir.path().join("sync");

        // Create source DB
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE items(id TEXT PRIMARY KEY, val TEXT);
             INSERT INTO items VALUES ('a', 'v1');",
        )
        .unwrap();
        drop(conn);

        // First baseline
        write_baseline(&db_path, &sync_dir).unwrap();

        // Update source and write again
        let conn = Connection::open(&db_path).unwrap();
        conn.execute("UPDATE items SET val = 'v2' WHERE id = 'a'", [])
            .unwrap();
        drop(conn);

        write_baseline(&db_path, &sync_dir).unwrap();

        // Verify it has the updated data
        let baseline_conn = Connection::open(sync_dir.join("baseline.db")).unwrap();
        let val: String = baseline_conn
            .query_row("SELECT val FROM items WHERE id = 'a'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(val, "v2");
    }
}
