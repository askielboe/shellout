use std::collections::{HashMap, HashSet};

use rusqlite::Connection;
use rusqlite::OptionalExtension;
use rust_decimal::Decimal;
use rust_decimal::prelude::*;

use crate::models::{Account, CategoryTarget, Recurrence, ScheduledTransaction, Transaction};

/// Errors that can occur during database operations.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum DbError {
    OpenFailed { message: String },
    QueryFailed { message: String },
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DbError::OpenFailed { message } => write!(f, "Failed to open database: {}", message),
            DbError::QueryFailed { message } => write!(f, "Query failed: {}", message),
        }
    }
}

impl std::error::Error for DbError {}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Opens a SQLite database in read-only mode.
pub fn open_readonly(db_path: &str) -> Result<Connection, DbError> {
    Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| DbError::OpenFailed {
        message: e.to_string(),
    })
}

/// Opens a SQLite database in read-write mode.
pub fn open_readwrite(db_path: &str) -> Result<Connection, DbError> {
    Connection::open(db_path).map_err(|e| DbError::OpenFailed {
        message: e.to_string(),
    })
}

mod reads;
mod schema;
mod writes;

pub use reads::*;
pub use schema::*;
pub use writes::*;

/// Converts a f64 database value to a `Decimal`.
pub fn decimal_from_db(value: f64) -> Decimal {
    Decimal::from_f64(value).unwrap_or(Decimal::ZERO)
}

/// Converts a `Decimal` to f64 for database storage.
pub fn decimal_to_db(value: Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

/// Allowed table/column pairs for dynamic SQL queries.
const ALLOWED_STRING_SET_QUERIES: &[(&str, &str)] = &[
    ("hidden_categories", "category_name"),
    ("ignored_categories", "category_name"),
    ("inflow_categories", "category_name"),
    ("archived_accounts", "account_name"),
    ("folded_headers", "header_name"),
];

/// Loads all values from a single-column table.
///
/// Only accepts table/column pairs from a hardcoded allowlist to prevent SQL injection.
pub fn load_string_set(
    conn: &Connection,
    table: &str,
    column: &str,
) -> Result<Vec<String>, DbError> {
    if !ALLOWED_STRING_SET_QUERIES
        .iter()
        .any(|(t, c)| *t == table && *c == column)
    {
        return Err(DbError::QueryFailed {
            message: format!("Disallowed table/column pair: {}/{}", table, column),
        });
    }
    let sql = format!("SELECT {} FROM {}", column, table);
    let mut stmt = conn.prepare(&sql).map_err(query_err)?;
    let items = stmt
        .query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(query_err)?;
    Ok(items)
}

/// Converts a `rusqlite::Error` into a `DbError::QueryFailed`.
pub fn query_err(e: rusqlite::Error) -> DbError {
    DbError::QueryFailed {
        message: e.to_string(),
    }
}

/// Parses a database row into a `Transaction`.
///
/// Expects the row to have columns in standard order:
/// id, account_name, date, description, category_name, user_category,
/// amount, balance, currency, cleared, next_month, notes.
/// Column list for transaction `SELECT`s, in the positional order expected by
/// [`row_to_transaction`]. Keep the two in sync when adding columns.
const TX_COLUMNS: &str = "id, account_name, date, description, category_name, \
     user_category, amount, balance, currency, cleared, next_month, notes";

pub fn row_to_transaction(row: &rusqlite::Row) -> rusqlite::Result<Transaction> {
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
        notes: row.get(11)?,
    })
}

/// Allowed table/column pairs for ordered queries.
const ALLOWED_ORDER_QUERIES: &[(&str, &str)] = &[
    ("category_order", "category_name"),
    ("account_order", "account_name"),
];

/// Loads an ordered list of strings from a table with a position column.
///
/// Only accepts table/column pairs from a hardcoded allowlist to prevent SQL injection.
pub fn load_order(conn: &Connection, table: &str, column: &str) -> Result<Vec<String>, DbError> {
    if !ALLOWED_ORDER_QUERIES
        .iter()
        .any(|(t, c)| *t == table && *c == column)
    {
        return Err(DbError::QueryFailed {
            message: format!("Disallowed table/column pair: {}/{}", table, column),
        });
    }
    let sql = format!("SELECT {} FROM {} ORDER BY position", column, table);
    let mut stmt = conn.prepare(&sql).map_err(query_err)?;
    let order = stmt
        .query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(query_err)?;
    Ok(order)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;
