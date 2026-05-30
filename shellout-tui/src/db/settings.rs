use color_eyre::Result;
use rusqlite::{Connection, params};

pub fn load_budget_start_date(conn: &Connection) -> Result<Option<String>> {
    Ok(shellout_core::db::load_budget_start_date(conn)?)
}

pub fn save_budget_start_date(conn: &Connection, date: Option<&str>) -> Result<()> {
    shellout_core::db::save_budget_start_date(conn, date)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn load_buffer_target(conn: &Connection) -> Result<Option<String>> {
    let mut stmt = conn.prepare("SELECT text_value FROM settings WHERE key = 'buffer_target'")?;
    let result = stmt.query_row([], |row| row.get::<_, Option<String>>(0));
    match result {
        Ok(value) => Ok(value),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn save_buffer_target(conn: &Connection, value: Option<&str>) -> Result<()> {
    match value {
        Some(v) if !v.is_empty() => {
            conn.execute(
                "INSERT OR REPLACE INTO settings (key, value, text_value) VALUES ('buffer_target', 0, ?1)",
                params![v],
            )?;
        }
        _ => {
            conn.execute("DELETE FROM settings WHERE key = 'buffer_target'", [])?;
        }
    }
    Ok(())
}

pub fn load_folded_headers(conn: &Connection) -> Result<Vec<String>> {
    Ok(shellout_core::db::load_folded_headers(conn)?)
}

pub fn fold_header(conn: &Connection, header: &str) -> Result<()> {
    shellout_core::db::fold_header(conn, header).map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn unfold_header(conn: &Connection, header: &str) -> Result<()> {
    shellout_core::db::unfold_header(conn, header).map_err(|e| color_eyre::eyre::eyre!("{e}"))
}
