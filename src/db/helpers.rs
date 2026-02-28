use color_eyre::Result;
use rusqlite::{Connection, params};
use rust_decimal::Decimal;
use rust_decimal::prelude::*;

pub(super) fn decimal_to_db(value: Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

pub(super) fn make_placeholders(count: usize) -> String {
    std::iter::repeat_n("?", count)
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn load_string_set(conn: &Connection, table: &str, column: &str) -> Result<Vec<String>> {
    let sql = format!("SELECT {} FROM {}", column, table);
    let mut stmt = conn.prepare(&sql)?;
    let items = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(items)
}

pub(super) fn add_to_string_set(
    conn: &Connection,
    table: &str,
    column: &str,
    value: &str,
) -> Result<()> {
    let sql = format!("INSERT OR IGNORE INTO {} ({}) VALUES (?1)", table, column);
    conn.execute(&sql, params![value])?;
    Ok(())
}

pub(super) fn remove_from_string_set(
    conn: &Connection,
    table: &str,
    column: &str,
    value: &str,
) -> Result<()> {
    let sql = format!("DELETE FROM {} WHERE {} = ?1", table, column);
    conn.execute(&sql, params![value])?;
    Ok(())
}

pub(super) fn save_order(
    conn: &Connection,
    table: &str,
    column: &str,
    items: &[String],
) -> Result<()> {
    conn.execute(&format!("DELETE FROM {}", table), [])?;
    let sql = format!(
        "INSERT INTO {} ({}, position) VALUES (?1, ?2)",
        table, column
    );
    let mut stmt = conn.prepare(&sql)?;
    for (i, name) in items.iter().enumerate() {
        stmt.execute(params![name, i as i64])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;
    use rust_decimal_macros::dec;

    fn setup_test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_db(&conn).unwrap();
        conn
    }

    // Decimal conversion tests
    #[test]
    fn test_decimal_to_db_positive() {
        assert!((decimal_to_db(dec!(123.45)) - 123.45).abs() < 0.001);
    }

    #[test]
    fn test_decimal_to_db_negative() {
        assert!((decimal_to_db(dec!(-99.99)) - (-99.99)).abs() < 0.001);
    }

    #[test]
    fn test_decimal_to_db_zero() {
        assert_eq!(decimal_to_db(Decimal::ZERO), 0.0);
    }

    // Placeholder tests
    #[test]
    fn test_make_placeholders_single() {
        assert_eq!(make_placeholders(1), "?");
    }

    #[test]
    fn test_make_placeholders_multiple() {
        assert_eq!(make_placeholders(3), "?, ?, ?");
    }

    #[test]
    fn test_make_placeholders_zero() {
        assert_eq!(make_placeholders(0), "");
    }

    #[test]
    fn test_make_placeholders_large() {
        let result = make_placeholders(5);
        assert_eq!(result, "?, ?, ?, ?, ?");
    }

    // String set tests
    #[test]
    fn test_load_string_set_empty() {
        let conn = setup_test_db();
        let result = load_string_set(&conn, "hidden_categories", "category_name").unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_add_and_load_string_set() {
        let conn = setup_test_db();
        add_to_string_set(&conn, "hidden_categories", "category_name", "Food").unwrap();
        add_to_string_set(&conn, "hidden_categories", "category_name", "Bills").unwrap();
        let result = load_string_set(&conn, "hidden_categories", "category_name").unwrap();
        assert_eq!(result.len(), 2);
        assert!(result.contains(&"Food".to_string()));
        assert!(result.contains(&"Bills".to_string()));
    }

    #[test]
    fn test_add_to_string_set_idempotent() {
        let conn = setup_test_db();
        add_to_string_set(&conn, "hidden_categories", "category_name", "Food").unwrap();
        add_to_string_set(&conn, "hidden_categories", "category_name", "Food").unwrap();
        let result = load_string_set(&conn, "hidden_categories", "category_name").unwrap();
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn test_remove_from_string_set() {
        let conn = setup_test_db();
        add_to_string_set(&conn, "hidden_categories", "category_name", "Food").unwrap();
        add_to_string_set(&conn, "hidden_categories", "category_name", "Bills").unwrap();
        remove_from_string_set(&conn, "hidden_categories", "category_name", "Food").unwrap();
        let result = load_string_set(&conn, "hidden_categories", "category_name").unwrap();
        assert_eq!(result, vec!["Bills"]);
    }

    #[test]
    fn test_remove_from_string_set_nonexistent() {
        let conn = setup_test_db();
        let result = remove_from_string_set(&conn, "hidden_categories", "category_name", "Food");
        assert!(result.is_ok());
    }

    // Save order tests
    #[test]
    fn test_save_and_load_order() {
        let conn = setup_test_db();
        let items = vec!["A".to_string(), "B".to_string(), "C".to_string()];
        save_order(&conn, "category_order", "category_name", &items).unwrap();
        let loaded =
            shellout_core::db::load_order(&conn, "category_order", "category_name").unwrap();
        assert_eq!(loaded, items);
    }

    #[test]
    fn test_save_order_replaces_existing() {
        let conn = setup_test_db();
        save_order(&conn, "category_order", "category_name", &["X".to_string()]).unwrap();
        save_order(
            &conn,
            "category_order",
            "category_name",
            &["A".to_string(), "B".to_string()],
        )
        .unwrap();
        let loaded =
            shellout_core::db::load_order(&conn, "category_order", "category_name").unwrap();
        assert_eq!(loaded, vec!["A", "B"]);
    }

    #[test]
    fn test_save_order_preserves_position() {
        let conn = setup_test_db();
        let items = vec![
            "Third".to_string(),
            "First".to_string(),
            "Second".to_string(),
        ];
        save_order(&conn, "category_order", "category_name", &items).unwrap();
        let loaded =
            shellout_core::db::load_order(&conn, "category_order", "category_name").unwrap();
        assert_eq!(loaded[0], "Third");
        assert_eq!(loaded[1], "First");
        assert_eq!(loaded[2], "Second");
    }
}
