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
