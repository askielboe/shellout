use std::collections::{HashMap, HashSet};

use rusqlite::Connection;
use rusqlite::OptionalExtension;
use rusqlite::session::Session;
use rust_decimal::Decimal;
use rust_decimal::prelude::*;

use crate::calculate_budget_for_month;
use crate::models::{
    Account, CategorySum, CategoryTarget, Recurrence, ScheduledTransaction, Transaction,
};
use crate::month_utils::current_month;

/// Tables tracked by the session extension for sync.
pub const SYNCED_TABLES: &[&str] = &[
    "transactions",
    "budget_allowances",
    "scheduled_transactions",
    "schedule_matches",
    "category_targets",
    "category_order",
    "hidden_categories",
    "ignored_categories",
    "inflow_categories",
    "archived_accounts",
    "account_order",
    "folded_headers",
    "ignored_recurring_suggestions",
];

/// Errors that can occur during database operations.
#[derive(Debug, uniffi::Error)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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

/// All data needed to render the budget view for a single month.
#[derive(uniffi::Record)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BudgetViewData {
    /// Per-category budget summaries for the requested month.
    pub category_sums: Vec<CategorySum>,
    /// Ordered list of categories/headers from the category_order table.
    pub category_order: Vec<String>,
    /// Categories that should be visually hidden.
    pub hidden_categories: Vec<String>,
    /// Categories excluded from budget totals.
    pub ignored_categories: Vec<String>,
    /// Categories marked as income sources.
    pub inflow_categories: Vec<String>,
    /// All non-archived transactions.
    pub transactions: Vec<Transaction>,
    /// Optional budget start date filter.
    pub budget_start_date: Option<String>,
}

/// Loads all budget view data for a given month from the database.
///
/// This is the primary FFI entry point for the iOS app. It opens the database
/// read-only, runs all queries, computes budget data, and returns everything
/// the view needs in a single call.
#[uniffi::export]
pub fn load_budget_view_data(db_path: String, month: String) -> Result<BudgetViewData, DbError> {
    let conn = open_readonly(&db_path)?;

    let archived_accounts = load_archived_accounts(&conn)?;
    let transactions = load_transactions(&conn, &archived_accounts)?;
    let all_budgets = load_all_budgets(&conn)?;
    let schedules = load_scheduled_transactions(&conn)?;
    let targets = load_category_targets(&conn)?;
    let category_order = load_category_order(&conn)?;
    let hidden_categories = load_hidden_categories(&conn)?;
    let ignored_categories = load_ignored_categories(&conn)?;
    let inflow_categories = load_inflow_categories(&conn)?;
    let budget_start_date = load_budget_start_date(&conn)?;

    let result = calculate_budget_for_month(
        transactions.clone(),
        archived_accounts,
        all_budgets,
        schedules,
        targets,
        inflow_categories.clone(),
        budget_start_date.clone(),
        month,
        current_month(),
    );

    Ok(BudgetViewData {
        category_sums: result.category_sums,
        category_order,
        hidden_categories,
        ignored_categories,
        inflow_categories,
        transactions,
        budget_start_date,
    })
}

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

/// Initializes the database schema, creating all required tables and running migrations.
///
/// This is idempotent — safe to call on an already-initialized database.
/// Uses `CREATE TABLE IF NOT EXISTS` for tables and `ALTER TABLE ADD COLUMN`
/// (ignoring errors) for schema migrations.
pub fn init_db(conn: &Connection) -> Result<(), DbError> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS transactions (
            id TEXT PRIMARY KEY,
            account_name TEXT NOT NULL,
            date TEXT NOT NULL,
            description TEXT NOT NULL,
            category_name TEXT NOT NULL,
            user_category TEXT,
            amount REAL NOT NULL,
            balance REAL NOT NULL,
            currency TEXT NOT NULL
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_transactions_date ON transactions(date DESC)",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_transactions_account_date ON transactions(account_name, date DESC)",
        [],
    )
    .map_err(query_err)?;
    let _ = conn.execute("ALTER TABLE transactions ADD COLUMN user_category TEXT", []);
    conn.execute(
        "CREATE TABLE IF NOT EXISTS archived_accounts (
            account_name TEXT PRIMARY KEY
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS account_order (
            account_name TEXT PRIMARY KEY,
            position INTEGER NOT NULL
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS category_order (
            category_name TEXT PRIMARY KEY,
            position INTEGER NOT NULL
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS budget_allowances (
            category_name TEXT NOT NULL,
            month TEXT NOT NULL,
            amount REAL NOT NULL,
            PRIMARY KEY (category_name, month)
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS hidden_categories (
            category_name TEXT PRIMARY KEY
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS ignored_categories (
            category_name TEXT PRIMARY KEY
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS inflow_categories (
            category_name TEXT PRIMARY KEY
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS scheduled_transactions (
            id TEXT PRIMARY KEY,
            description TEXT NOT NULL,
            category TEXT NOT NULL,
            amount REAL NOT NULL,
            currency TEXT NOT NULL DEFAULT 'DKK',
            recurrence TEXT NOT NULL,
            next_date TEXT NOT NULL,
            created_at TEXT NOT NULL
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS schedule_matches (
            schedule_id TEXT NOT NULL,
            transaction_id TEXT NOT NULL,
            matched_at TEXT NOT NULL,
            PRIMARY KEY (schedule_id, transaction_id)
        )",
        [],
    )
    .map_err(query_err)?;
    let _ = conn.execute(
        "ALTER TABLE transactions ADD COLUMN cleared INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE transactions ADD COLUMN reconciled INTEGER NOT NULL DEFAULT 0",
        [],
    );
    conn.execute(
        "CREATE TABLE IF NOT EXISTS category_targets (
            id TEXT PRIMARY KEY,
            category_name TEXT NOT NULL,
            target_amount REAL NOT NULL,
            target_date TEXT NOT NULL,
            saved_amount REAL NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        )",
        [],
    )
    .map_err(query_err)?;
    let _ = conn.execute(
        "ALTER TABLE category_targets ADD COLUMN saved_amount REAL NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE category_targets ADD COLUMN recurrence TEXT",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE transactions ADD COLUMN next_month INTEGER NOT NULL DEFAULT 0",
        [],
    );
    conn.execute(
        "CREATE TABLE IF NOT EXISTS folded_headers (
            header_name TEXT PRIMARY KEY
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS ignored_recurring_suggestions (
            suggestion_id TEXT PRIMARY KEY,
            ignored_at TEXT NOT NULL
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value INTEGER NOT NULL
        )",
        [],
    )
    .map_err(query_err)?;
    let _ = conn.execute("ALTER TABLE settings ADD COLUMN text_value TEXT", []);
    conn.execute(
        "CREATE TABLE IF NOT EXISTS sync_state (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        )",
        [],
    )
    .map_err(query_err)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS changeset_log (
            seq INTEGER PRIMARY KEY AUTOINCREMENT,
            origin_device TEXT NOT NULL,
            origin_seq INTEGER NOT NULL,
            changeset BLOB NOT NULL,
            applied_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE(origin_device, origin_seq)
        )",
        [],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Imports transactions from a JSON string into the database.
///
/// Returns `(imported, skipped)` counts. Existing transactions (by ID) are skipped.
/// The caller is responsible for reading the file and stripping BOM if needed.
#[cfg(feature = "serde")]
pub fn import_transactions(
    conn: &Connection,
    json_content: &str,
) -> Result<(usize, usize), DbError> {
    use crate::models::JsonTransaction;
    use rusqlite::params;

    let json_transactions: Vec<JsonTransaction> =
        serde_json::from_str(json_content).map_err(|e| DbError::QueryFailed {
            message: format!("Failed to parse JSON: {}", e),
        })?;

    let mut imported = 0;
    let mut skipped = 0;

    for jt in json_transactions {
        let t = jt.into_transaction();
        let amount_f64 = decimal_to_db(t.amount);
        let balance_f64 = decimal_to_db(t.balance);
        let result = conn
            .execute(
                "INSERT OR IGNORE INTO transactions (id, account_name, date, description, category_name, amount, balance, currency)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    t.id,
                    t.account_name,
                    t.date,
                    t.description,
                    t.category_name,
                    amount_f64,
                    balance_f64,
                    t.currency
                ],
            )
            .map_err(query_err)?;
        if result > 0 {
            imported += 1;
        } else {
            skipped += 1;
        }
    }

    Ok((imported, skipped))
}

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
/// amount, balance, currency, cleared, next_month.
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
// Query functions
// ---------------------------------------------------------------------------

/// Loads all transactions, excluding those from archived accounts.
pub fn load_transactions(
    conn: &Connection,
    archived_accounts: &[String],
) -> Result<Vec<Transaction>, DbError> {
    let sql = if archived_accounts.is_empty() {
        "SELECT id, account_name, date, description, category_name, user_category, \
                amount, balance, currency, cleared, next_month \
         FROM transactions ORDER BY date DESC, id DESC"
            .to_string()
    } else {
        let placeholders: String = std::iter::repeat_n("?", archived_accounts.len())
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "SELECT id, account_name, date, description, category_name, user_category, \
                    amount, balance, currency, cleared, next_month \
             FROM transactions \
             WHERE account_name NOT IN ({}) \
             ORDER BY date DESC, id DESC",
            placeholders
        )
    };

    let mut stmt = conn.prepare(&sql).map_err(query_err)?;

    let params: Vec<&dyn rusqlite::types::ToSql> = archived_accounts
        .iter()
        .map(|s| s as &dyn rusqlite::types::ToSql)
        .collect();

    let rows = stmt
        .query_map(params.as_slice(), row_to_transaction)
        .map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Loads all transactions without any archive filtering.
pub fn load_all_transactions(conn: &Connection) -> Result<Vec<Transaction>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, account_name, date, description, category_name, user_category, \
                    amount, balance, currency, cleared, next_month \
             FROM transactions ORDER BY date DESC, id DESC",
        )
        .map_err(query_err)?;

    let rows = stmt.query_map([], row_to_transaction).map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Loads a single transaction by its ID, or `None` if not found.
pub fn load_transaction_by_id(conn: &Connection, id: &str) -> Result<Option<Transaction>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, account_name, date, description, category_name, user_category, \
                    amount, balance, currency, cleared, next_month \
             FROM transactions WHERE id = ?1",
        )
        .map_err(query_err)?;

    stmt.query_row([id], row_to_transaction)
        .optional()
        .map_err(query_err)
}

/// Loads all distinct categories from transactions and category_order.
pub fn load_categories(conn: &Connection) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT category FROM (
                SELECT category_name AS category FROM transactions WHERE category_name != ''
                UNION
                SELECT user_category AS category FROM transactions WHERE user_category IS NOT NULL AND user_category != ''
                UNION
                SELECT category_name AS category FROM category_order WHERE category_name NOT LIKE '=%'
            ) ORDER BY category",
        )
        .map_err(query_err)?;
    let categories = stmt
        .query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(query_err)?;
    Ok(categories)
}

/// Loads all distinct payee descriptions.
pub fn load_payees(conn: &Connection) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT description FROM transactions WHERE description != '' ORDER BY description",
        )
        .map_err(query_err)?;
    let payees = stmt
        .query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(query_err)?;
    Ok(payees)
}

/// Loads budget allowances for all months.
pub fn load_all_budgets(
    conn: &Connection,
) -> Result<HashMap<String, HashMap<String, Decimal>>, DbError> {
    let mut stmt = conn
        .prepare("SELECT month, category_name, amount FROM budget_allowances")
        .map_err(query_err)?;
    let mut result: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                decimal_from_db(row.get(2)?),
            ))
        })
        .map_err(query_err)?;
    for row in rows {
        let (month, category, amount) = row.map_err(query_err)?;
        result.entry(month).or_default().insert(category, amount);
    }
    Ok(result)
}

/// Loads all scheduled transactions ordered by next date.
pub fn load_scheduled_transactions(
    conn: &Connection,
) -> Result<Vec<ScheduledTransaction>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, description, category, amount, currency, recurrence, next_date, created_at \
             FROM scheduled_transactions ORDER BY next_date ASC",
        )
        .map_err(query_err)?;

    let rows = stmt
        .query_map([], |row| {
            let recurrence_str: String = row.get(5)?;
            let recurrence =
                Recurrence::from_db_string(&recurrence_str).unwrap_or(Recurrence::Once);
            Ok(ScheduledTransaction {
                id: row.get(0)?,
                description: row.get(1)?,
                category: row.get(2)?,
                amount: decimal_from_db(row.get(3)?),
                currency: row.get(4)?,
                recurrence,
                next_date: row.get(6)?,
                created_at: row.get(7)?,
            })
        })
        .map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Loads all category targets ordered by target date.
pub fn load_category_targets(conn: &Connection) -> Result<Vec<CategoryTarget>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, category_name, target_amount, target_date, saved_amount, created_at, recurrence \
             FROM category_targets ORDER BY target_date ASC",
        )
        .map_err(query_err)?;

    let rows = stmt
        .query_map([], |row| {
            let recurrence_str: Option<String> = row.get(6)?;
            Ok(CategoryTarget {
                id: row.get(0)?,
                category_name: row.get(1)?,
                target_amount: decimal_from_db(row.get(2)?),
                target_date: row.get(3)?,
                saved_amount: decimal_from_db(row.get(4)?),
                created_at: row.get(5)?,
                recurrence: recurrence_str.and_then(|s| Recurrence::from_db_string(&s)),
            })
        })
        .map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Loads the category display order.
pub fn load_category_order(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_order(conn, "category_order", "category_name")
}

/// Loads the account display order.
pub fn load_account_order(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_order(conn, "account_order", "account_name")
}

/// Loads hidden category names.
pub fn load_hidden_categories(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_string_set(conn, "hidden_categories", "category_name")
}

/// Loads ignored category names.
pub fn load_ignored_categories(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_string_set(conn, "ignored_categories", "category_name")
}

/// Loads inflow category names.
pub fn load_inflow_categories(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_string_set(conn, "inflow_categories", "category_name")
}

/// Loads the budget start date setting.
pub fn load_budget_start_date(conn: &Connection) -> Result<Option<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT text_value FROM settings WHERE key = 'budget_start_date'")
        .map_err(query_err)?;
    let mut rows = stmt.query([]).map_err(query_err)?;
    if let Some(row) = rows.next().map_err(query_err)? {
        let value: Option<String> = row.get(0).map_err(query_err)?;
        Ok(value)
    } else {
        Ok(None)
    }
}

/// Loads archived account names.
pub fn load_archived_accounts(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_string_set(conn, "archived_accounts", "account_name")
}

/// Loads accounts with their most recent balance.
pub fn load_accounts(conn: &Connection) -> Result<Vec<Account>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT t1.account_name, t1.balance, t1.currency
             FROM transactions t1
             INNER JOIN (
                 SELECT account_name, MAX(date) as max_date
                 FROM transactions
                 GROUP BY account_name
             ) t2 ON t1.account_name = t2.account_name AND t1.date = t2.max_date
             GROUP BY t1.account_name
             ORDER BY t1.account_name",
        )
        .map_err(query_err)?;

    let rows = stmt
        .query_map([], |row| {
            Ok(Account {
                name: row.get(0)?,
                balance: decimal_from_db(row.get(1)?),
                currency: row.get(2)?,
            })
        })
        .map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Finds candidate transactions that could match a scheduled transaction.
///
/// Filters by amount tolerance (10%, min 1.0) and excludes already-matched
/// and archived-account transactions. Results sorted by date proximity.
pub fn get_candidate_transactions(
    conn: &Connection,
    schedule: &ScheduledTransaction,
) -> Result<Vec<Transaction>, DbError> {
    let amount_f64 = decimal_to_db(schedule.amount);
    let amount_tolerance = (amount_f64.abs() * 0.1).max(1.0);
    let min_amount = amount_f64 - amount_tolerance;
    let max_amount = amount_f64 + amount_tolerance;

    let mut stmt = conn
        .prepare(
            "SELECT t.id, t.account_name, t.date, t.description, t.category_name, t.user_category, \
                    t.amount, t.balance, t.currency, t.cleared, t.next_month
             FROM transactions t
             LEFT JOIN schedule_matches sm ON t.id = sm.transaction_id AND sm.schedule_id = ?1
             LEFT JOIN archived_accounts aa ON t.account_name = aa.account_name
             WHERE sm.transaction_id IS NULL
               AND aa.account_name IS NULL
               AND t.amount BETWEEN ?2 AND ?3
             ORDER BY ABS(julianday(t.date) - julianday(?4)) ASC
             LIMIT 50",
        )
        .map_err(query_err)?;

    let rows = stmt
        .query_map(
            rusqlite::params![schedule.id, min_amount, max_amount, schedule.next_date],
            row_to_transaction,
        )
        .map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Loads IDs of transactions already matched to schedules.
pub fn load_matched_transaction_ids(conn: &Connection) -> Result<HashSet<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT transaction_id FROM schedule_matches")
        .map_err(query_err)?;
    let ids = stmt
        .query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<HashSet<String>, _>>()
        .map_err(query_err)?;
    Ok(ids)
}

/// Loads IDs of ignored recurring transaction suggestions.
pub fn load_ignored_recurring_suggestions(conn: &Connection) -> Result<HashSet<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT suggestion_id FROM ignored_recurring_suggestions")
        .map_err(query_err)?;
    let ids = stmt
        .query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<HashSet<String>, _>>()
        .map_err(query_err)?;
    Ok(ids)
}

// ---------------------------------------------------------------------------
// Budget write operations
// ---------------------------------------------------------------------------

/// Saves a budget allowance for a category and month.
pub fn save_budget(
    conn: &Connection,
    category: &str,
    month: &str,
    amount: Decimal,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR REPLACE INTO budget_allowances (category_name, month, amount) VALUES (?1, ?2, ?3)",
        rusqlite::params![category, month, decimal_to_db(amount)],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Deletes a budget allowance for a category and month.
pub fn delete_budget(conn: &Connection, category: &str, month: &str) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM budget_allowances WHERE category_name = ?1 AND month = ?2",
        rusqlite::params![category, month],
    )
    .map_err(query_err)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Transaction write operations
// ---------------------------------------------------------------------------

/// Generates SQL placeholders for IN clauses (e.g., "?, ?, ?").
fn make_placeholders(count: usize) -> String {
    std::iter::repeat_n("?", count)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Updates the user-assigned category for a single transaction.
pub fn update_user_category(
    conn: &Connection,
    transaction_id: &str,
    category: &str,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE transactions SET user_category = ?1 WHERE id = ?2",
        rusqlite::params![category, transaction_id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Updates the user-assigned category for multiple transactions at once.
pub fn update_user_category_bulk(
    conn: &Connection,
    ids: &[&str],
    category: &str,
) -> Result<(), DbError> {
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "UPDATE transactions SET user_category = ?1 WHERE id IN ({})",
        make_placeholders(ids.len())
    );
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![&category];
    params.extend(ids.iter().map(|id| id as &dyn rusqlite::ToSql));
    conn.execute(&sql, rusqlite::params_from_iter(params))
        .map_err(query_err)?;
    Ok(())
}

/// Sets the cleared flag on a single transaction.
pub fn set_transaction_cleared(
    conn: &Connection,
    transaction_id: &str,
    cleared: bool,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE transactions SET cleared = ?1 WHERE id = ?2",
        rusqlite::params![cleared as i32, transaction_id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Sets the cleared flag on multiple transactions at once.
pub fn set_transactions_cleared_bulk(
    conn: &Connection,
    ids: &[&str],
    cleared: bool,
) -> Result<(), DbError> {
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "UPDATE transactions SET cleared = ?1 WHERE id IN ({})",
        make_placeholders(ids.len())
    );
    let cleared_val = cleared as i32;
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![&cleared_val];
    params.extend(ids.iter().map(|id| id as &dyn rusqlite::ToSql));
    conn.execute(&sql, rusqlite::params_from_iter(params))
        .map_err(query_err)?;
    Ok(())
}

/// Sets the next_month flag on a single transaction.
pub fn set_transaction_next_month(
    conn: &Connection,
    transaction_id: &str,
    next_month: bool,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE transactions SET next_month = ?1 WHERE id = ?2",
        rusqlite::params![next_month as i32, transaction_id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Sets the next_month flag on multiple transactions at once.
pub fn set_transactions_next_month_bulk(
    conn: &Connection,
    ids: &[&str],
    next_month: bool,
) -> Result<(), DbError> {
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "UPDATE transactions SET next_month = ?1 WHERE id IN ({})",
        make_placeholders(ids.len())
    );
    let next_month_val = next_month as i32;
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![&next_month_val];
    params.extend(ids.iter().map(|id| id as &dyn rusqlite::ToSql));
    conn.execute(&sql, rusqlite::params_from_iter(params))
        .map_err(query_err)?;
    Ok(())
}

/// Renames a payee (description) across all matching transactions.
/// Returns the IDs of affected transactions.
pub fn rename_payee(
    conn: &Connection,
    old_payee: &str,
    new_payee: &str,
) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT id FROM transactions WHERE description = ?1")
        .map_err(query_err)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![old_payee], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)?;

    conn.execute(
        "UPDATE transactions SET description = ?1 WHERE description = ?2",
        rusqlite::params![new_payee, old_payee],
    )
    .map_err(query_err)?;

    Ok(ids)
}

/// Unassigns a category from all transactions that have it.
/// Returns the IDs of affected transactions.
pub fn unassign_category(conn: &Connection, category: &str) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT id FROM transactions WHERE user_category = ?1")
        .map_err(query_err)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![category], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)?;

    conn.execute(
        "UPDATE transactions SET user_category = NULL WHERE user_category = ?1",
        rusqlite::params![category],
    )
    .map_err(query_err)?;

    Ok(ids)
}

/// Reassigns transactions from one category to another.
/// Returns the IDs of affected transactions.
pub fn reassign_category(
    conn: &Connection,
    old_category: &str,
    new_category: &str,
) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT id FROM transactions WHERE user_category = ?1")
        .map_err(query_err)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![old_category], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)?;

    conn.execute(
        "UPDATE transactions SET user_category = ?1 WHERE user_category = ?2",
        rusqlite::params![new_category, old_category],
    )
    .map_err(query_err)?;

    Ok(ids)
}

// ---------------------------------------------------------------------------
// Schedule write operations
// ---------------------------------------------------------------------------

/// Saves or replaces a scheduled transaction.
pub fn save_scheduled_transaction(
    conn: &Connection,
    schedule: &ScheduledTransaction,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR REPLACE INTO scheduled_transactions
         (id, description, category, amount, currency, recurrence, next_date, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![
            schedule.id,
            schedule.description,
            schedule.category,
            decimal_to_db(schedule.amount),
            schedule.currency,
            schedule.recurrence.to_db_string(),
            schedule.next_date,
            schedule.created_at
        ],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Deletes a scheduled transaction by ID.
pub fn delete_scheduled_transaction(conn: &Connection, id: &str) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM scheduled_transactions WHERE id = ?1",
        rusqlite::params![id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Renames a payee across all scheduled transactions.
/// Returns the IDs of affected schedules.
pub fn rename_schedule_payee(
    conn: &Connection,
    old_payee: &str,
    new_payee: &str,
) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT id FROM scheduled_transactions WHERE description = ?1")
        .map_err(query_err)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![old_payee], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)?;

    conn.execute(
        "UPDATE scheduled_transactions SET description = ?1 WHERE description = ?2",
        rusqlite::params![new_payee, old_payee],
    )
    .map_err(query_err)?;

    Ok(ids)
}

/// Updates the next occurrence date for a scheduled transaction.
pub fn update_schedule_next_date(
    conn: &Connection,
    id: &str,
    next_date: &str,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE scheduled_transactions SET next_date = ?1 WHERE id = ?2",
        rusqlite::params![next_date, id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Links a transaction to a schedule as a match.
pub fn save_schedule_match(
    conn: &Connection,
    schedule_id: &str,
    transaction_id: &str,
) -> Result<(), DbError> {
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT OR IGNORE INTO schedule_matches (schedule_id, transaction_id, matched_at)
         VALUES (?1, ?2, ?3)",
        rusqlite::params![schedule_id, transaction_id, now],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Marks a recurring suggestion as ignored.
pub fn ignore_recurring_suggestion(conn: &Connection, suggestion_id: &str) -> Result<(), DbError> {
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT OR IGNORE INTO ignored_recurring_suggestions (suggestion_id, ignored_at) VALUES (?1, ?2)",
        rusqlite::params![suggestion_id, now],
    )
    .map_err(query_err)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Target CRUD + category metadata writes
// ---------------------------------------------------------------------------

/// Saves or replaces a category target.
pub fn save_category_target(conn: &Connection, target: &CategoryTarget) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR REPLACE INTO category_targets
         (id, category_name, target_amount, target_date, saved_amount, created_at, recurrence)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            target.id,
            target.category_name,
            decimal_to_db(target.target_amount),
            target.target_date,
            decimal_to_db(target.saved_amount),
            target.created_at,
            target.recurrence.map(|r| r.to_db_string())
        ],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Deletes a category target by ID.
pub fn delete_category_target(conn: &Connection, id: &str) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM category_targets WHERE id = ?1",
        rusqlite::params![id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Adds a value to a single-column set table (INSERT OR IGNORE).
pub fn add_to_string_set(
    conn: &Connection,
    table: &str,
    column: &str,
    value: &str,
) -> Result<(), DbError> {
    let sql = format!("INSERT OR IGNORE INTO {} ({}) VALUES (?1)", table, column);
    conn.execute(&sql, rusqlite::params![value])
        .map_err(query_err)?;
    Ok(())
}

/// Removes a value from a single-column set table.
pub fn remove_from_string_set(
    conn: &Connection,
    table: &str,
    column: &str,
    value: &str,
) -> Result<(), DbError> {
    let sql = format!("DELETE FROM {} WHERE {} = ?1", table, column);
    conn.execute(&sql, rusqlite::params![value])
        .map_err(query_err)?;
    Ok(())
}

/// Persists an ordered list of items into a table with a position column.
pub fn save_order(
    conn: &Connection,
    table: &str,
    column: &str,
    items: &[String],
) -> Result<(), DbError> {
    conn.execute(&format!("DELETE FROM {}", table), [])
        .map_err(query_err)?;
    let sql = format!(
        "INSERT INTO {} ({}, position) VALUES (?1, ?2)",
        table, column
    );
    let mut stmt = conn.prepare(&sql).map_err(query_err)?;
    for (i, name) in items.iter().enumerate() {
        stmt.execute(rusqlite::params![name, i as i64])
            .map_err(query_err)?;
    }
    Ok(())
}

/// Adds a category to hidden_categories.
pub fn hide_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    add_to_string_set(conn, "hidden_categories", "category_name", name)
}

/// Removes a category from hidden_categories.
pub fn unhide_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    remove_from_string_set(conn, "hidden_categories", "category_name", name)
}

/// Adds a category to ignored_categories.
pub fn ignore_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    add_to_string_set(conn, "ignored_categories", "category_name", name)
}

/// Removes a category from ignored_categories.
pub fn unignore_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    remove_from_string_set(conn, "ignored_categories", "category_name", name)
}

/// Adds a category to inflow_categories.
pub fn add_inflow_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    add_to_string_set(conn, "inflow_categories", "category_name", name)
}

/// Removes a category from inflow_categories.
pub fn remove_inflow_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    remove_from_string_set(conn, "inflow_categories", "category_name", name)
}

/// Persists the category ordering.
pub fn save_category_order(conn: &Connection, categories: &[String]) -> Result<(), DbError> {
    save_order(conn, "category_order", "category_name", categories)
}

/// Renames a category across all tables in the database.
/// Returns the IDs of affected transactions.
pub fn rename_category(
    conn: &Connection,
    old_name: &str,
    new_name: &str,
) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT id FROM transactions WHERE user_category = ?1")
        .map_err(query_err)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![old_name], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)?;

    conn.execute(
        "UPDATE transactions SET user_category = ?1 WHERE user_category = ?2",
        rusqlite::params![new_name, old_name],
    )
    .map_err(query_err)?;

    conn.execute(
        "UPDATE category_order SET category_name = ?1 WHERE category_name = ?2",
        rusqlite::params![new_name, old_name],
    )
    .map_err(query_err)?;

    conn.execute(
        "UPDATE budget_allowances SET category_name = ?1 WHERE category_name = ?2",
        rusqlite::params![new_name, old_name],
    )
    .map_err(query_err)?;

    conn.execute(
        "UPDATE hidden_categories SET category_name = ?1 WHERE category_name = ?2",
        rusqlite::params![new_name, old_name],
    )
    .map_err(query_err)?;

    conn.execute(
        "UPDATE ignored_categories SET category_name = ?1 WHERE category_name = ?2",
        rusqlite::params![new_name, old_name],
    )
    .map_err(query_err)?;

    conn.execute(
        "UPDATE inflow_categories SET category_name = ?1 WHERE category_name = ?2",
        rusqlite::params![new_name, old_name],
    )
    .map_err(query_err)?;

    conn.execute(
        "UPDATE category_targets SET category_name = ?1, id = ?3 WHERE category_name = ?2",
        rusqlite::params![new_name, old_name, format!("target-{}", new_name)],
    )
    .map_err(query_err)?;

    conn.execute(
        "UPDATE scheduled_transactions SET category = ?1 WHERE category = ?2",
        rusqlite::params![new_name, old_name],
    )
    .map_err(query_err)?;

    Ok(ids)
}

// ---------------------------------------------------------------------------
// Account writes + synced settings
// ---------------------------------------------------------------------------

/// Archives an account.
pub fn archive_account(conn: &Connection, account_name: &str) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR IGNORE INTO archived_accounts (account_name) VALUES (?1)",
        rusqlite::params![account_name],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Unarchives an account.
pub fn unarchive_account(conn: &Connection, account_name: &str) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM archived_accounts WHERE account_name = ?1",
        rusqlite::params![account_name],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Persists the account ordering.
pub fn save_account_order(conn: &Connection, accounts: &[String]) -> Result<(), DbError> {
    save_order(conn, "account_order", "account_name", accounts)
}

/// Adds a header to the folded headers set.
pub fn fold_header(conn: &Connection, header: &str) -> Result<(), DbError> {
    add_to_string_set(conn, "folded_headers", "header_name", header)
}

/// Removes a header from the folded headers set.
pub fn unfold_header(conn: &Connection, header: &str) -> Result<(), DbError> {
    remove_from_string_set(conn, "folded_headers", "header_name", header)
}

/// Saves or clears the budget start date setting.
pub fn save_budget_start_date(conn: &Connection, date: Option<&str>) -> Result<(), DbError> {
    match date {
        Some(d) if !d.is_empty() => {
            conn.execute(
                "INSERT OR REPLACE INTO settings (key, value, text_value) VALUES ('budget_start_date', 0, ?1)",
                rusqlite::params![d],
            )
            .map_err(query_err)?;
        }
        _ => {
            conn.execute("DELETE FROM settings WHERE key = 'budget_start_date'", [])
                .map_err(query_err)?;
        }
    }
    Ok(())
}

/// Loads folded headers from the database.
pub fn load_folded_headers(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_string_set(conn, "folded_headers", "header_name")
}

// ---------------------------------------------------------------------------
// Sync changeset capture
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// UniFFI exports for changeset-returning writes (used by iOS HTTP sync)
// ---------------------------------------------------------------------------

/// Saves a budget allowance and returns the raw changeset bytes (if any rows changed).
#[uniffi::export]
pub fn save_budget_returning_changeset(
    db_path: String,
    category: String,
    month: String,
    amount: String,
) -> Result<Option<Vec<u8>>, DbError> {
    let conn = open_readwrite(&db_path)?;
    let decimal_amount = Decimal::from_str(&amount).map_err(|e| DbError::QueryFailed {
        message: format!("Invalid amount '{}': {}", amount, e),
    })?;
    let ((), changeset) = capture_changeset(&conn, |conn| {
        save_budget(conn, &category, &month, decimal_amount)
    })?;
    Ok(changeset)
}

/// Deletes a budget allowance and returns the raw changeset bytes (if any rows changed).
#[uniffi::export]
pub fn delete_budget_returning_changeset(
    db_path: String,
    category: String,
    month: String,
) -> Result<Option<Vec<u8>>, DbError> {
    let conn = open_readwrite(&db_path)?;
    let ((), changeset) = capture_changeset(&conn, |conn| delete_budget(conn, &category, &month))?;
    Ok(changeset)
}

/// Applies a binary changeset to the database.
///
/// Delegates to `sync::apply_changeset()` with REPLACE conflict resolution.
/// Used by iOS to apply changesets pulled from the HTTP server.
#[uniffi::export]
pub fn apply_changeset_to_db(db_path: String, changeset: Vec<u8>) -> Result<(), DbError> {
    let conn = open_readwrite(&db_path)?;
    crate::sync::apply_changeset(&conn, &changeset)
}

// ---------------------------------------------------------------------------
// UniFFI exports for device ID and sequence tracking (used by iOS HTTP sync)
// ---------------------------------------------------------------------------

/// Loads (or creates) the device ID from the sync_state table.
#[uniffi::export]
pub fn load_device_id(db_path: String) -> Result<String, DbError> {
    let conn = open_readwrite(&db_path)?;
    crate::sync::ensure_sync_state_table(&conn)?;
    crate::sync::load_or_create_device_id(&conn)
}

/// Loads the next sequence number for this device.
#[uniffi::export]
pub fn load_next_seq_ffi(db_path: String) -> Result<i64, DbError> {
    let conn = open_readonly(&db_path)?;
    crate::sync::ensure_sync_state_table(&conn)?;
    let seq = crate::sync::load_next_seq(&conn)?;
    Ok(seq as i64)
}

/// Saves the next sequence number for this device.
#[uniffi::export]
pub fn save_next_seq_ffi(db_path: String, seq: i64) -> Result<(), DbError> {
    let conn = open_readwrite(&db_path)?;
    crate::sync::ensure_sync_state_table(&conn)?;
    crate::sync::save_next_seq(&conn, seq as u64)
}

/// Loads the server pull cursor (last server sequence seen during pull).
/// Reads "server_last_seq" from sync_state, defaults to 0.
#[uniffi::export]
pub fn load_server_seq(db_path: String) -> Result<i64, DbError> {
    let conn = open_readonly(&db_path)?;
    crate::sync::ensure_sync_state_table(&conn)?;
    let val: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = 'server_last_seq'",
            [],
            |row| row.get(0),
        )
        .ok();
    Ok(val.and_then(|s| s.parse().ok()).unwrap_or(0))
}

/// Saves the server pull cursor (last server sequence seen during pull).
/// Writes "server_last_seq" to sync_state.
#[uniffi::export]
pub fn save_server_seq(db_path: String, seq: i64) -> Result<(), DbError> {
    let conn = open_readwrite(&db_path)?;
    crate::sync::ensure_sync_state_table(&conn)?;
    conn.execute(
        "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('server_last_seq', ?1)",
        [seq.to_string()],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Clears device identity (device_id and next_seq) from the sync_state table.
///
/// Call this after downloading a baseline database to ensure this device
/// generates its own unique identity instead of inheriting one from the source.
#[uniffi::export]
pub fn clear_sync_identity(db_path: String) -> Result<(), DbError> {
    let conn = open_readwrite(&db_path)?;
    crate::sync::ensure_sync_state_table(&conn)?;
    conn.execute(
        "DELETE FROM sync_state WHERE key IN ('device_id', 'next_seq')",
        [],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Writes a specific device ID to the sync_state table.
///
/// Used by iOS to persist a per-install device ID (from UserDefaults) into
/// the database after baseline downloads or DB resets.
#[uniffi::export]
pub fn save_device_id(db_path: String, device_id: String) -> Result<(), DbError> {
    let conn = open_readwrite(&db_path)?;
    crate::sync::ensure_sync_state_table(&conn)?;
    crate::sync::save_device_id(&conn, &device_id)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    /// Minimal schema for testing — only the tables our queries touch.
    fn init_test_db(conn: &Connection) {
        conn.execute_batch(
            "
            CREATE TABLE transactions (
                id TEXT PRIMARY KEY,
                account_name TEXT NOT NULL,
                date TEXT NOT NULL,
                description TEXT NOT NULL,
                category_name TEXT NOT NULL,
                user_category TEXT,
                amount REAL NOT NULL,
                balance REAL NOT NULL,
                currency TEXT NOT NULL,
                cleared INTEGER NOT NULL DEFAULT 0,
                next_month INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE archived_accounts (
                account_name TEXT PRIMARY KEY
            );
            CREATE TABLE budget_allowances (
                category_name TEXT NOT NULL,
                month TEXT NOT NULL,
                amount REAL NOT NULL,
                PRIMARY KEY (category_name, month)
            );
            CREATE TABLE scheduled_transactions (
                id TEXT PRIMARY KEY,
                description TEXT NOT NULL,
                category TEXT NOT NULL,
                amount REAL NOT NULL,
                currency TEXT NOT NULL DEFAULT 'DKK',
                recurrence TEXT NOT NULL,
                next_date TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE category_targets (
                id TEXT PRIMARY KEY,
                category_name TEXT NOT NULL,
                target_amount REAL NOT NULL,
                target_date TEXT NOT NULL,
                saved_amount REAL NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                recurrence TEXT
            );
            CREATE TABLE category_order (
                category_name TEXT PRIMARY KEY,
                position INTEGER NOT NULL
            );
            CREATE TABLE hidden_categories (
                category_name TEXT PRIMARY KEY
            );
            CREATE TABLE ignored_categories (
                category_name TEXT PRIMARY KEY
            );
            CREATE TABLE inflow_categories (
                category_name TEXT PRIMARY KEY
            );
            CREATE TABLE settings (
                key TEXT PRIMARY KEY,
                value INTEGER NOT NULL DEFAULT 0,
                text_value TEXT
            );
            CREATE TABLE account_order (
                account_name TEXT PRIMARY KEY,
                position INTEGER NOT NULL
            );
            CREATE TABLE schedule_matches (
                schedule_id TEXT NOT NULL,
                transaction_id TEXT NOT NULL,
                matched_at TEXT NOT NULL,
                PRIMARY KEY (schedule_id, transaction_id)
            );
            CREATE TABLE ignored_recurring_suggestions (
                suggestion_id TEXT PRIMARY KEY,
                ignored_at TEXT NOT NULL
            );
            ",
        )
        .unwrap();
    }

    fn setup_test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_test_db(&conn);
        conn
    }

    fn insert_tx(conn: &Connection, id: &str, account: &str, date: &str, amount: f64) {
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES (?1, ?2, ?3, 'Test', 'Food', ?4, 0, 'DKK', 0, 0)",
            rusqlite::params![id, account, date, amount],
        )
        .unwrap();
    }

    // -- load_transactions tests --

    #[test]
    fn test_load_transactions_returns_all() {
        let conn = setup_test_db();
        insert_tx(&conn, "t1", "Checking", "2025-06-01", -100.0);
        insert_tx(&conn, "t2", "Checking", "2025-06-15", -50.0);

        let txs = load_transactions(&conn, &[]).unwrap();
        assert_eq!(txs.len(), 2);
        // Sorted by date DESC, id DESC
        assert_eq!(txs[0].id, "t2");
        assert_eq!(txs[1].id, "t1");
    }

    #[test]
    fn test_load_transactions_excludes_archived() {
        let conn = setup_test_db();
        insert_tx(&conn, "t1", "Checking", "2025-06-01", -100.0);
        insert_tx(&conn, "t2", "OldAccount", "2025-06-01", -50.0);

        let archived = vec!["OldAccount".to_string()];
        let txs = load_transactions(&conn, &archived).unwrap();
        assert_eq!(txs.len(), 1);
        assert_eq!(txs[0].id, "t1");
    }

    #[test]
    fn test_load_transactions_parses_fields() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-15', 'Grocery', 'Shopping', 'Food', -50.25, 1000.0, 'DKK', 1, 0)",
            [],
        ).unwrap();

        let txs = load_transactions(&conn, &[]).unwrap();
        assert_eq!(txs.len(), 1);
        let t = &txs[0];
        assert_eq!(t.id, "t1");
        assert_eq!(t.account_name, "Checking");
        assert_eq!(t.date, "2025-06-15");
        assert_eq!(t.description, "Grocery");
        assert_eq!(t.category_name, "Shopping");
        assert_eq!(t.user_category, Some("Food".to_string()));
        assert_eq!(t.amount, dec!(-50.25));
        assert_eq!(t.balance, dec!(1000));
        assert_eq!(t.currency, "DKK");
        assert!(t.cleared);
        assert!(!t.next_month);
    }

    // -- load_all_transactions tests --

    #[test]
    fn test_load_all_transactions_includes_archived() {
        let conn = setup_test_db();
        insert_tx(&conn, "t1", "Checking", "2025-06-01", -100.0);
        insert_tx(&conn, "t2", "OldAccount", "2025-06-01", -50.0);
        conn.execute(
            "INSERT INTO archived_accounts (account_name) VALUES ('OldAccount')",
            [],
        )
        .unwrap();

        let txs = load_all_transactions(&conn).unwrap();
        assert_eq!(txs.len(), 2);
    }

    // -- load_categories tests --

    #[test]
    fn test_load_categories_from_transactions_and_order() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-01', 'Test', 'Food', 'Groceries', -50, 0, 'DKK', 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO category_order (category_name, position) VALUES ('Transport', 0)",
            [],
        )
        .unwrap();

        let categories = load_categories(&conn).unwrap();
        assert!(categories.contains(&"Food".to_string()));
        assert!(categories.contains(&"Groceries".to_string()));
        assert!(categories.contains(&"Transport".to_string()));
    }

    #[test]
    fn test_load_categories_excludes_headers() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO category_order (category_name, position) VALUES ('=Bills', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO category_order (category_name, position) VALUES ('Rent', 1)",
            [],
        )
        .unwrap();

        let categories = load_categories(&conn).unwrap();
        assert!(!categories.contains(&"=Bills".to_string()));
        assert!(categories.contains(&"Rent".to_string()));
    }

    // -- load_payees tests --

    #[test]
    fn test_load_payees() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-01', 'Netto', 'Food', -50, 0, 'DKK', 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t2', 'Checking', '2025-06-02', 'Aldi', 'Food', -30, 0, 'DKK', 0, 0)",
            [],
        ).unwrap();

        let payees = load_payees(&conn).unwrap();
        assert_eq!(payees, vec!["Aldi", "Netto"]);
    }

    // -- load_all_budgets tests --

    #[test]
    fn test_load_all_budgets_empty() {
        let conn = setup_test_db();
        let budgets = load_all_budgets(&conn).unwrap();
        assert!(budgets.is_empty());
    }

    #[test]
    fn test_load_all_budgets_returns_data() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO budget_allowances (month, category_name, amount) VALUES ('2025-06', 'Food', 500.0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO budget_allowances (month, category_name, amount) VALUES ('2025-06', 'Transport', 200.0)",
            [],
        ).unwrap();

        let budgets = load_all_budgets(&conn).unwrap();
        assert_eq!(budgets.len(), 1);
        assert_eq!(budgets["2025-06"]["Food"], dec!(500));
        assert_eq!(budgets["2025-06"]["Transport"], dec!(200));
    }

    // -- load_scheduled_transactions tests --

    #[test]
    fn test_load_scheduled_transactions_empty() {
        let conn = setup_test_db();
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert!(schedules.is_empty());
    }

    #[test]
    fn test_load_scheduled_transactions_parses_recurrence() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO scheduled_transactions (id, description, category, amount, currency, recurrence, next_date, created_at) \
             VALUES ('s1', 'Netflix', 'Entertainment', -15.99, 'DKK', 'monthly_1', '2025-06-01', '2025-01-01')",
            [],
        ).unwrap();

        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert_eq!(schedules.len(), 1);
        assert_eq!(schedules[0].recurrence, Recurrence::Monthly(1));
        assert_eq!(schedules[0].amount, dec!(-15.99));
    }

    // -- load_category_targets tests --

    #[test]
    fn test_load_category_targets_empty() {
        let conn = setup_test_db();
        let targets = load_category_targets(&conn).unwrap();
        assert!(targets.is_empty());
    }

    #[test]
    fn test_load_category_targets_with_recurrence() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO category_targets (id, category_name, target_amount, target_date, saved_amount, created_at, recurrence) \
             VALUES ('t1', 'Rent', 1500, '2025-06', 0, '2025-01-01', 'monthly_1')",
            [],
        ).unwrap();

        let targets = load_category_targets(&conn).unwrap();
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].recurrence, Some(Recurrence::Monthly(1)));
    }

    // -- load_category_order tests --

    #[test]
    fn test_load_category_order_empty() {
        let conn = setup_test_db();
        let order = load_category_order(&conn).unwrap();
        assert!(order.is_empty());
    }

    #[test]
    fn test_load_category_order_returns_ordered() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO category_order (category_name, position) VALUES ('=Bills', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO category_order (category_name, position) VALUES ('Rent', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO category_order (category_name, position) VALUES ('Food', 2)",
            [],
        )
        .unwrap();

        let order = load_category_order(&conn).unwrap();
        assert_eq!(order, vec!["=Bills", "Rent", "Food"]);
    }

    // -- load_account_order tests --

    #[test]
    fn test_load_account_order_empty() {
        let conn = setup_test_db();
        let order = load_account_order(&conn).unwrap();
        assert!(order.is_empty());
    }

    #[test]
    fn test_load_account_order_returns_ordered() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO account_order (account_name, position) VALUES ('Checking', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO account_order (account_name, position) VALUES ('Savings', 1)",
            [],
        )
        .unwrap();

        let order = load_account_order(&conn).unwrap();
        assert_eq!(order, vec!["Checking", "Savings"]);
    }

    // -- string set tests --

    #[test]
    fn test_load_hidden_categories() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO hidden_categories (category_name) VALUES ('Transfers')",
            [],
        )
        .unwrap();

        let hidden = load_hidden_categories(&conn).unwrap();
        assert_eq!(hidden, vec!["Transfers"]);
    }

    #[test]
    fn test_load_ignored_categories() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO ignored_categories (category_name) VALUES ('Internal')",
            [],
        )
        .unwrap();

        let ignored = load_ignored_categories(&conn).unwrap();
        assert_eq!(ignored, vec!["Internal"]);
    }

    #[test]
    fn test_load_inflow_categories() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO inflow_categories (category_name) VALUES ('Salary')",
            [],
        )
        .unwrap();

        let inflow = load_inflow_categories(&conn).unwrap();
        assert_eq!(inflow, vec!["Salary"]);
    }

    // -- load_budget_start_date tests --

    #[test]
    fn test_load_budget_start_date_none() {
        let conn = setup_test_db();
        let date = load_budget_start_date(&conn).unwrap();
        assert_eq!(date, None);
    }

    #[test]
    fn test_load_budget_start_date_some() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO settings (key, value, text_value) VALUES ('budget_start_date', 0, '2025-01-01')",
            [],
        ).unwrap();

        let date = load_budget_start_date(&conn).unwrap();
        assert_eq!(date, Some("2025-01-01".to_string()));
    }

    // -- load_archived_accounts tests --

    #[test]
    fn test_load_archived_accounts_empty() {
        let conn = setup_test_db();
        let archived = load_archived_accounts(&conn).unwrap();
        assert!(archived.is_empty());
    }

    #[test]
    fn test_load_archived_accounts_returns_data() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO archived_accounts (account_name) VALUES ('OldAccount')",
            [],
        )
        .unwrap();

        let archived = load_archived_accounts(&conn).unwrap();
        assert_eq!(archived, vec!["OldAccount"]);
    }

    // -- load_accounts tests --

    #[test]
    fn test_load_accounts_empty() {
        let conn = setup_test_db();
        let accounts = load_accounts(&conn).unwrap();
        assert!(accounts.is_empty());
    }

    #[test]
    fn test_load_accounts_returns_most_recent_balance() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-01', 'Test', 'Food', -50, 1000, 'DKK', 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t2', 'Checking', '2025-06-15', 'Test', 'Food', -30, 950, 'DKK', 0, 0)",
            [],
        ).unwrap();

        let accounts = load_accounts(&conn).unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].name, "Checking");
        assert_eq!(accounts[0].balance, dec!(950));
        assert_eq!(accounts[0].currency, "DKK");
    }

    // -- get_candidate_transactions tests --

    #[test]
    fn test_get_candidate_transactions_empty() {
        let conn = setup_test_db();
        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
        assert!(candidates.is_empty());
    }

    #[test]
    fn test_get_candidate_transactions_by_amount() {
        let conn = setup_test_db();
        insert_tx(&conn, "t1", "Checking", "2025-02-15", -15.99);
        insert_tx(&conn, "t2", "Checking", "2025-02-15", -100.0);

        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].id, "t1");
    }

    #[test]
    fn test_get_candidate_transactions_excludes_matched() {
        let conn = setup_test_db();
        insert_tx(&conn, "t1", "Checking", "2025-02-15", -15.99);
        insert_tx(&conn, "t2", "Checking", "2025-02-14", -15.99);
        conn.execute(
            "INSERT INTO schedule_matches (schedule_id, transaction_id, matched_at) VALUES ('sched-1', 't1', '2025-01-01')",
            [],
        ).unwrap();

        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].id, "t2");
    }

    #[test]
    fn test_get_candidate_transactions_excludes_archived() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'ArchivedAccount', '2025-02-15', 'Payee', 'Category', -15.99, 0, 'DKK', 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO archived_accounts (account_name) VALUES ('ArchivedAccount')",
            [],
        )
        .unwrap();

        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
        assert!(candidates.is_empty());
    }

    // -- load_matched_transaction_ids tests --

    #[test]
    fn test_load_matched_transaction_ids_empty() {
        let conn = setup_test_db();
        let matched = load_matched_transaction_ids(&conn).unwrap();
        assert!(matched.is_empty());
    }

    #[test]
    fn test_load_matched_transaction_ids_returns_data() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO schedule_matches (schedule_id, transaction_id, matched_at) VALUES ('s1', 't1', '2025-01-01')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO schedule_matches (schedule_id, transaction_id, matched_at) VALUES ('s1', 't2', '2025-01-01')",
            [],
        ).unwrap();

        let matched = load_matched_transaction_ids(&conn).unwrap();
        assert_eq!(matched.len(), 2);
        assert!(matched.contains("t1"));
        assert!(matched.contains("t2"));
    }

    // -- load_ignored_recurring_suggestions tests --

    #[test]
    fn test_load_ignored_recurring_suggestions_empty() {
        let conn = setup_test_db();
        let ignored = load_ignored_recurring_suggestions(&conn).unwrap();
        assert!(ignored.is_empty());
    }

    #[test]
    fn test_load_ignored_recurring_suggestions_returns_data() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO ignored_recurring_suggestions (suggestion_id, ignored_at) VALUES ('sg1', '2025-01-01')",
            [],
        ).unwrap();

        let ignored = load_ignored_recurring_suggestions(&conn).unwrap();
        assert_eq!(ignored.len(), 1);
        assert!(ignored.contains("sg1"));
    }

    // -- row_to_transaction tests --

    #[test]
    fn test_row_to_transaction() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-01-15', 'Grocery', 'Shopping', 'Food', -50.25, 1000.0, 'DKK', 1, 0)",
            [],
        ).unwrap();

        let mut stmt = conn.prepare(
            "SELECT id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month FROM transactions"
        ).unwrap();
        let tx = stmt.query_row([], row_to_transaction).unwrap();

        assert_eq!(tx.id, "t1");
        assert_eq!(tx.description, "Grocery");
        assert_eq!(tx.amount, dec!(-50.25));
        assert!(tx.cleared);
    }

    // -- decimal helpers tests --

    #[test]
    fn test_decimal_roundtrip() {
        let original = dec!(12345.67);
        let db_value = decimal_to_db(original);
        let restored = decimal_from_db(db_value);
        assert!((original - restored).abs() < dec!(0.01));
    }

    // -- Integration test --

    #[test]
    fn test_load_budget_view_data_integration() {
        let conn = setup_test_db();

        // Insert some transactions
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-15', 'Groceries', 'Food', -200, 1000, 'DKK', 1, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t2', 'Checking', '2025-06-01', 'Salary', 'Income', 5000, 5000, 'DKK', 1, 0)",
            [],
        ).unwrap();

        // Insert budget
        conn.execute(
            "INSERT INTO budget_allowances (month, category_name, amount) VALUES ('2025-06', 'Food', 500)",
            [],
        ).unwrap();

        // Insert category order
        conn.execute(
            "INSERT INTO category_order (category_name, position) VALUES ('=Essentials', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO category_order (category_name, position) VALUES ('Food', 1)",
            [],
        )
        .unwrap();

        // Insert inflow category
        conn.execute(
            "INSERT INTO inflow_categories (category_name) VALUES ('Income')",
            [],
        )
        .unwrap();

        // We can't call load_budget_view_data directly because it needs a file path.
        // Instead test the internal pieces together.
        let archived = load_archived_accounts(&conn).unwrap();
        let txs = load_transactions(&conn, &archived).unwrap();
        let all_budgets = load_all_budgets(&conn).unwrap();
        let schedules = load_scheduled_transactions(&conn).unwrap();
        let targets = load_category_targets(&conn).unwrap();
        let inflow = load_inflow_categories(&conn).unwrap();
        let budget_start = load_budget_start_date(&conn).unwrap();

        let result = calculate_budget_for_month(
            txs.clone(),
            archived,
            all_budgets,
            schedules,
            targets,
            inflow,
            budget_start,
            "2025-06".to_string(),
            "2025-06".to_string(),
        );

        let food = result
            .category_sums
            .iter()
            .find(|s| s.category == "Food")
            .expect("Food category should exist");
        assert_eq!(food.outflow, dec!(200));
        assert_eq!(food.budget, Some(dec!(500)));
        assert!(food.all_cleared);

        let income = result
            .category_sums
            .iter()
            .find(|s| s.category == "Income")
            .expect("Income category should exist");
        assert_eq!(income.inflow, dec!(5000));

        // Verify other data was loaded
        let order = load_category_order(&conn).unwrap();
        assert_eq!(order, vec!["=Essentials", "Food"]);
    }

    // -- save_budget / delete_budget tests --

    #[test]
    fn test_save_budget() {
        let conn = setup_test_db();
        save_budget(&conn, "Food", "2025-06", dec!(500)).unwrap();

        let budgets = load_all_budgets(&conn).unwrap();
        assert_eq!(budgets["2025-06"]["Food"], dec!(500));
    }

    #[test]
    fn test_save_budget_overwrites() {
        let conn = setup_test_db();
        save_budget(&conn, "Food", "2025-06", dec!(500)).unwrap();
        save_budget(&conn, "Food", "2025-06", dec!(600)).unwrap();

        let budgets = load_all_budgets(&conn).unwrap();
        assert_eq!(budgets["2025-06"]["Food"], dec!(600));
    }

    #[test]
    fn test_delete_budget() {
        let conn = setup_test_db();
        save_budget(&conn, "Food", "2025-06", dec!(500)).unwrap();
        delete_budget(&conn, "Food", "2025-06").unwrap();

        let budgets = load_all_budgets(&conn).unwrap();
        assert!(
            budgets.is_empty()
                || !budgets.contains_key("2025-06")
                || !budgets["2025-06"].contains_key("Food")
        );
    }
}
