use color_eyre::Result;
use rusqlite::{Connection, params};

use super::helpers::{add_to_string_set, load_string_set, remove_from_string_set};

pub fn load_panel_sizes(conn: &Connection) -> Result<(u16, u16)> {
    let mut stmt = conn.prepare(
        "SELECT key, value FROM settings WHERE key IN ('left_panel_width', 'right_panel_width')",
    )?;
    let mut left: Option<u16> = None;
    let mut right: Option<u16> = None;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    for row in rows {
        let (key, value) = row?;
        match key.as_str() {
            "left_panel_width" => left = Some(value as u16),
            "right_panel_width" => right = Some(value as u16),
            _ => {}
        }
    }
    Ok((left.unwrap_or(30), right.unwrap_or(40)))
}

pub fn save_panel_sizes(conn: &Connection, left: u16, right: u16) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES ('left_panel_width', ?1)",
        params![left as i64],
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES ('right_panel_width', ?1)",
        params![right as i64],
    )?;
    Ok(())
}

pub fn load_budget_start_date(conn: &Connection) -> Result<Option<String>> {
    let mut stmt =
        conn.prepare("SELECT text_value FROM settings WHERE key = 'budget_start_date'")?;
    let result = stmt.query_row([], |row| row.get::<_, Option<String>>(0));
    match result {
        Ok(value) => Ok(value),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn save_budget_start_date(conn: &Connection, date: Option<&str>) -> Result<()> {
    match date {
        Some(d) if !d.is_empty() => {
            conn.execute(
                "INSERT OR REPLACE INTO settings (key, value, text_value) VALUES ('budget_start_date', 0, ?1)",
                params![d],
            )?;
        }
        _ => {
            conn.execute("DELETE FROM settings WHERE key = 'budget_start_date'", [])?;
        }
    }
    Ok(())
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

pub fn load_sync_config(conn: &Connection) -> Result<Option<(String, String)>> {
    let mut stmt = conn.prepare("SELECT text_value FROM settings WHERE key = 'sync_username'")?;
    let username: Option<String> = stmt.query_row([], |row| row.get(0)).unwrap_or(None);

    let mut stmt = conn.prepare("SELECT text_value FROM settings WHERE key = 'sync_password'")?;
    let password: Option<String> = stmt.query_row([], |row| row.get(0)).unwrap_or(None);

    match (username, password) {
        (Some(u), Some(p)) if !u.is_empty() && !p.is_empty() => Ok(Some((u, p))),
        _ => Ok(None),
    }
}

pub fn save_sync_setting(conn: &Connection, key: &str, value: Option<&str>) -> Result<()> {
    let full_key = format!("sync_{}", key);
    match value {
        Some(v) if !v.is_empty() => {
            conn.execute(
                "INSERT OR REPLACE INTO settings (key, value, text_value) VALUES (?1, 0, ?2)",
                params![full_key, v],
            )?;
        }
        _ => {
            conn.execute("DELETE FROM settings WHERE key = ?1", params![full_key])?;
        }
    }
    Ok(())
}

pub fn load_sync_setting(conn: &Connection, key: &str) -> Result<Option<String>> {
    let full_key = format!("sync_{}", key);
    let mut stmt = conn.prepare("SELECT text_value FROM settings WHERE key = ?1")?;
    let result = stmt.query_row(params![full_key], |row| row.get::<_, Option<String>>(0));
    match result {
        Ok(value) => Ok(value),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn save_last_sync(conn: &Connection, timestamp: chrono::DateTime<chrono::Local>) -> Result<()> {
    let ts_str = timestamp.to_rfc3339();
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value, text_value) VALUES ('last_sync', 0, ?1)",
        params![ts_str],
    )?;
    Ok(())
}

pub fn load_last_sync(conn: &Connection) -> Result<Option<chrono::DateTime<chrono::Local>>> {
    let mut stmt = conn.prepare("SELECT text_value FROM settings WHERE key = 'last_sync'")?;
    let result: std::result::Result<String, _> = stmt.query_row([], |row| row.get(0));
    match result {
        Ok(ts_str) => {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&ts_str) {
                Ok(Some(dt.with_timezone(&chrono::Local)))
            } else {
                Ok(None)
            }
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn load_folded_headers(conn: &Connection) -> Result<Vec<String>> {
    load_string_set(conn, "folded_headers", "header_name")
}

pub fn fold_header(conn: &Connection, header: &str) -> Result<()> {
    add_to_string_set(conn, "folded_headers", "header_name", header)
}

pub fn unfold_header(conn: &Connection, header: &str) -> Result<()> {
    remove_from_string_set(conn, "folded_headers", "header_name", header)
}
