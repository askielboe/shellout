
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
    let conn = Connection::open_in_memory().unwrap();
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

    // Clear identity
    conn.execute(
        "DELETE FROM sync_state WHERE key IN ('device_id', 'next_seq')",
        [],
    )
    .unwrap();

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
    let conn = Connection::open_in_memory().unwrap();
    ensure_sync_state_table(&conn).unwrap();

    // Create an initial device_id
    let original = load_or_create_device_id(&conn).unwrap();

    // Overwrite with a custom ID
    let custom_id = "custom-persistent-id".to_string();
    save_device_id(&conn, &custom_id).unwrap();

    // Verify it stuck
    let loaded = load_or_create_device_id(&conn).unwrap();
    assert_eq!(loaded, custom_id);
    assert_ne!(loaded, original);
}
