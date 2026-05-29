use rusqlite::session::Session;

use super::*;

/// Returns the highest sequence number in the changeset log, or 0 if empty.
///
/// This is a global monotonic counter bumped by every synced write, so it
/// serves as a cheap validator for "has anything changed?" — clients can use
/// it as an HTTP `ETag` to short-circuit unchanged reloads with a `304`.
pub fn latest_changeset_seq(conn: &Connection) -> Result<i64, DbError> {
    conn.query_row(
        "SELECT COALESCE(MAX(seq), 0) FROM changeset_log",
        [],
        |row| row.get(0),
    )
    .map_err(query_err)
}

/// Executes a write operation within a SQLite session, capturing changes as a binary changeset.
///
/// Returns the result of the closure along with the changeset bytes (if any rows were modified).
/// The caller decides what to do with the bytes (send to server, write to file, etc.).
pub fn capture_changeset<F, T>(conn: &Connection, f: F) -> Result<(T, Option<Vec<u8>>), DbError>
where
    F: FnOnce(&Connection) -> Result<T, DbError>,
{
    crate::sync::ensure_sync_state_table(conn)?;

    let mut session = Session::new(conn).map_err(query_err)?;
    for table in SYNCED_TABLES {
        session.attach(Some(table)).map_err(query_err)?;
    }
    let result = f(conn)?;
    let changeset = if !session.is_empty() {
        let mut output = Vec::new();
        session.changeset_strm(&mut output).map_err(query_err)?;
        if output.is_empty() {
            None
        } else {
            Some(output)
        }
    } else {
        None
    };
    Ok((result, changeset))
}
