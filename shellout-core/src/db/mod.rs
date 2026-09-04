use std::collections::{HashMap, HashSet};

use rusqlite::Connection;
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
/// amount, currency, cleared, next_month, notes.
/// Column list for transaction `SELECT`s, in the positional order expected by
/// [`row_to_transaction`]. Keep the two in sync when adding columns.
const TX_COLUMNS: &str = "id, account_name, date, description, category_name, \
     user_category, amount, currency, cleared, next_month, notes";

pub fn row_to_transaction(row: &rusqlite::Row) -> rusqlite::Result<Transaction> {
    Ok(Transaction {
        id: row.get(0)?,
        account_name: row.get(1)?,
        date: row.get(2)?,
        description: row.get(3)?,
        category_name: row.get(4)?,
        user_category: row.get(5)?,
        amount: decimal_from_db(row.get(6)?),
        currency: row.get(7)?,
        cleared: row.get::<_, i32>(8)? != 0,
        next_month: row.get::<_, i32>(9)? != 0,
        notes: row.get(10)?,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;
