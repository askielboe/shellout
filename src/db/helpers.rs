use color_eyre::Result;
use rusqlite::{Connection, params};
use rust_decimal::Decimal;
use rust_decimal::prelude::*;

use crate::models::Transaction;

pub(super) fn decimal_from_db(value: f64) -> Decimal {
    Decimal::from_f64(value).unwrap_or(Decimal::ZERO)
}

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

pub(super) fn row_to_transaction(row: &rusqlite::Row) -> rusqlite::Result<Transaction> {
    Ok(Transaction {
        id: row.get(0)?,
        account_name: row.get(1)?,
        date: row.get(2)?,
        description: row.get(3)?,
        category_name: row.get(4)?,
        user_category: row.get(5)?,
        amount: decimal_from_db(row.get(6)?),
        balance: decimal_from_db(row.get(7)?),
        currency: row.get(8)?,
        cleared: row.get::<_, i32>(9)? != 0,
        next_month: row.get::<_, i32>(10)? != 0,
    })
}

pub(super) fn load_order(conn: &Connection, table: &str, column: &str) -> Result<Vec<String>> {
    let sql = format!("SELECT {} FROM {} ORDER BY position", column, table);
    let mut stmt = conn.prepare(&sql)?;
    let order = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(order)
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
    fn test_decimal_from_db_positive() {
        assert_eq!(decimal_from_db(123.45), dec!(123.45));
    }

    #[test]
    fn test_decimal_from_db_negative() {
        assert_eq!(decimal_from_db(-99.99), dec!(-99.99));
    }

    #[test]
    fn test_decimal_from_db_zero() {
        assert_eq!(decimal_from_db(0.0), Decimal::ZERO);
    }

    #[test]
    fn test_decimal_from_db_large_value() {
        assert_eq!(decimal_from_db(1_000_000.50), dec!(1000000.50));
    }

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

    #[test]
    fn test_decimal_roundtrip() {
        let original = dec!(12345.67);
        let db_value = decimal_to_db(original);
        let restored = decimal_from_db(db_value);
        assert!((original - restored).abs() < dec!(0.01));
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

    // Order tests
    #[test]
    fn test_load_order_empty() {
        let conn = setup_test_db();
        let result = load_order(&conn, "category_order", "category_name").unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_save_and_load_order() {
        let conn = setup_test_db();
        let items = vec!["A".to_string(), "B".to_string(), "C".to_string()];
        save_order(&conn, "category_order", "category_name", &items).unwrap();
        let loaded = load_order(&conn, "category_order", "category_name").unwrap();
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
        let loaded = load_order(&conn, "category_order", "category_name").unwrap();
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
        let loaded = load_order(&conn, "category_order", "category_name").unwrap();
        assert_eq!(loaded[0], "Third");
        assert_eq!(loaded[1], "First");
        assert_eq!(loaded[2], "Second");
    }

    // Row to transaction tests
    #[test]
    fn test_row_to_transaction() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month)
             VALUES ('t1', 'Checking', '2025-01-15', 'Grocery Store', 'Shopping', 'Food', -50.25, 1000.00, 'USD', 1, 0)",
            [],
        ).unwrap();

        let mut stmt = conn.prepare(
            "SELECT id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month FROM transactions"
        ).unwrap();
        let tx = stmt.query_row([], row_to_transaction).unwrap();

        assert_eq!(tx.id, "t1");
        assert_eq!(tx.account_name, "Checking");
        assert_eq!(tx.date, "2025-01-15");
        assert_eq!(tx.description, "Grocery Store");
        assert_eq!(tx.category_name, "Shopping");
        assert_eq!(tx.user_category, Some("Food".to_string()));
        assert_eq!(tx.amount, dec!(-50.25));
        assert_eq!(tx.balance, dec!(1000.00));
        assert_eq!(tx.currency, "USD");
        assert!(tx.cleared);
        assert!(!tx.next_month);
    }

    #[test]
    fn test_row_to_transaction_null_user_category() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month)
             VALUES ('t1', 'Checking', '2025-01-15', 'Test', 'Category', NULL, -10, 100, 'USD', 0, 1)",
            [],
        ).unwrap();

        let mut stmt = conn.prepare(
            "SELECT id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month FROM transactions"
        ).unwrap();
        let tx = stmt.query_row([], row_to_transaction).unwrap();

        assert!(tx.user_category.is_none());
        assert!(!tx.cleared);
        assert!(tx.next_month);
    }
}
