use std::{collections::HashMap, path::PathBuf};

use color_eyre::Result;
use directories::ProjectDirs;
use rusqlite::{Connection, params};
use rust_decimal::Decimal;
use rust_decimal::prelude::*;

use crate::models::{
    Account, CategoryTarget, JsonTransaction, Recurrence, ScheduledTransaction, Transaction,
};

fn decimal_from_db(value: f64) -> Decimal {
    Decimal::from_f64(value).unwrap_or(Decimal::ZERO)
}

fn decimal_to_db(value: Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

fn make_placeholders(count: usize) -> String {
    std::iter::repeat_n("?", count)
        .collect::<Vec<_>>()
        .join(", ")
}

fn load_string_set(conn: &Connection, table: &str, column: &str) -> Result<Vec<String>> {
    let sql = format!("SELECT {} FROM {}", column, table);
    let mut stmt = conn.prepare(&sql)?;
    let items = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(items)
}

fn add_to_string_set(conn: &Connection, table: &str, column: &str, value: &str) -> Result<()> {
    let sql = format!("INSERT OR IGNORE INTO {} ({}) VALUES (?1)", table, column);
    conn.execute(&sql, params![value])?;
    Ok(())
}

fn remove_from_string_set(conn: &Connection, table: &str, column: &str, value: &str) -> Result<()> {
    let sql = format!("DELETE FROM {} WHERE {} = ?1", table, column);
    conn.execute(&sql, params![value])?;
    Ok(())
}

fn row_to_transaction(row: &rusqlite::Row) -> rusqlite::Result<Transaction> {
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

pub fn get_db_path() -> Result<PathBuf> {
    let proj_dirs = ProjectDirs::from("", "", "shellout")
        .ok_or_else(|| color_eyre::eyre::eyre!("Could not determine data directory"))?;
    let data_dir = proj_dirs.data_dir();
    std::fs::create_dir_all(data_dir)?;
    Ok(data_dir.join("transactions.db"))
}

/// Initializes the database schema, creating tables and running migrations.
pub fn init_db(conn: &Connection) -> Result<()> {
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
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_transactions_date ON transactions(date DESC)",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_transactions_account_date ON transactions(account_name, date DESC)",
        [],
    )?;
    let _ = conn.execute("ALTER TABLE transactions ADD COLUMN user_category TEXT", []); // Ignore error if column already exists (schema migration)
    conn.execute(
        "CREATE TABLE IF NOT EXISTS archived_accounts (
            account_name TEXT PRIMARY KEY
        )",
        [],
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS account_order (
            account_name TEXT PRIMARY KEY,
            position INTEGER NOT NULL
        )",
        [],
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS category_order (
            category_name TEXT PRIMARY KEY,
            position INTEGER NOT NULL
        )",
        [],
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS budget_allowances (
            category_name TEXT NOT NULL,
            month TEXT NOT NULL,
            amount REAL NOT NULL,
            PRIMARY KEY (category_name, month)
        )",
        [],
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS hidden_categories (
            category_name TEXT PRIMARY KEY
        )",
        [],
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS ignored_categories (
            category_name TEXT PRIMARY KEY
        )",
        [],
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS inflow_categories (
            category_name TEXT PRIMARY KEY
        )",
        [],
    )?;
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
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS schedule_matches (
            schedule_id TEXT NOT NULL,
            transaction_id TEXT NOT NULL,
            matched_at TEXT NOT NULL,
            PRIMARY KEY (schedule_id, transaction_id)
        )",
        [],
    )?;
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
    )?;
    let _ = conn.execute(
        "ALTER TABLE category_targets ADD COLUMN saved_amount REAL NOT NULL DEFAULT 0",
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
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS ignored_recurring_suggestions (
            suggestion_id TEXT PRIMARY KEY,
            ignored_at TEXT NOT NULL
        )",
        [],
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value INTEGER NOT NULL
        )",
        [],
    )?;
    let _ = conn.execute("ALTER TABLE settings ADD COLUMN text_value TEXT", []);
    Ok(())
}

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

/// Imports transactions from a JSON file.
///
/// Returns `(imported, skipped)` counts. Existing transactions (by ID) are skipped.
pub fn import_transactions(conn: &mut Connection, path: &PathBuf) -> Result<(usize, usize)> {
    let content = std::fs::read_to_string(path)?;
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let json_transactions: Vec<JsonTransaction> = serde_json::from_str(content)?;

    let tx = conn.transaction()?;
    let mut imported = 0;
    let mut skipped = 0;

    for jt in json_transactions {
        let t = jt.into_transaction();
        let amount_f64 = decimal_to_db(t.amount);
        let balance_f64 = decimal_to_db(t.balance);
        let result = tx.execute(
            "INSERT OR IGNORE INTO transactions (id, account_name, date, description, category_name, amount, balance, currency)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![t.id, t.account_name, t.date, t.description, t.category_name, amount_f64, balance_f64, t.currency],
        )?;
        if result > 0 {
            imported += 1;
        } else {
            skipped += 1;
        }
    }

    tx.commit()?;
    Ok((imported, skipped))
}

/// Loads all transactions from the database, ordered by date descending.
pub fn load_transactions(conn: &Connection) -> Result<Vec<Transaction>> {
    let mut stmt = conn.prepare(
        "SELECT id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month
         FROM transactions ORDER BY date DESC, id DESC"
    )?;

    let transactions = stmt
        .query_map([], row_to_transaction)?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(transactions)
}

/// Loads all unique category names from transactions.
pub fn load_categories(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT category FROM (
            SELECT category_name AS category FROM transactions WHERE category_name != ''
            UNION
            SELECT user_category AS category FROM transactions WHERE user_category IS NOT NULL AND user_category != ''
            UNION
            SELECT category_name AS category FROM category_order WHERE category_name NOT LIKE '=%'
        ) ORDER BY category",
    )?;
    let categories = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(categories)
}

pub fn load_payees(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT description FROM transactions WHERE description != '' ORDER BY description"
    )?;
    let payees = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(payees)
}

/// Sets the user-defined category for a transaction.
pub fn update_user_category(conn: &Connection, transaction_id: &str, category: &str) -> Result<()> {
    conn.execute(
        "UPDATE transactions SET user_category = ?1 WHERE id = ?2",
        params![category, transaction_id],
    )?;
    Ok(())
}

pub fn update_user_category_bulk(conn: &Connection, ids: &[&str], category: &str) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "UPDATE transactions SET user_category = ?1 WHERE id IN ({})",
        make_placeholders(ids.len())
    );
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![&category];
    params.extend(ids.iter().map(|id| id as &dyn rusqlite::ToSql));
    conn.execute(&sql, rusqlite::params_from_iter(params))?;
    Ok(())
}

pub fn unassign_category(conn: &Connection, category: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT id FROM transactions WHERE user_category = ?1")?;
    let ids: Vec<String> = stmt
        .query_map(params![category], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    conn.execute(
        "UPDATE transactions SET user_category = NULL WHERE user_category = ?1",
        params![category],
    )?;

    Ok(ids)
}

pub fn reassign_category(
    conn: &Connection,
    old_category: &str,
    new_category: &str,
) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT id FROM transactions WHERE user_category = ?1")?;
    let ids: Vec<String> = stmt
        .query_map(params![old_category], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    conn.execute(
        "UPDATE transactions SET user_category = ?1 WHERE user_category = ?2",
        params![new_category, old_category],
    )?;

    Ok(ids)
}

pub fn rename_category(
    conn: &mut Connection,
    old_name: &str,
    new_name: &str,
) -> Result<Vec<String>> {
    let tx = conn.transaction()?;

    let mut stmt = tx.prepare("SELECT id FROM transactions WHERE user_category = ?1")?;
    let ids: Vec<String> = stmt
        .query_map(params![old_name], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    tx.execute(
        "UPDATE transactions SET user_category = ?1 WHERE user_category = ?2",
        params![new_name, old_name],
    )?;

    tx.execute(
        "UPDATE category_order SET category_name = ?1 WHERE category_name = ?2",
        params![new_name, old_name],
    )?;

    tx.execute(
        "UPDATE budget_allowances SET category_name = ?1 WHERE category_name = ?2",
        params![new_name, old_name],
    )?;

    tx.execute(
        "UPDATE hidden_categories SET category_name = ?1 WHERE category_name = ?2",
        params![new_name, old_name],
    )?;

    tx.execute(
        "UPDATE ignored_categories SET category_name = ?1 WHERE category_name = ?2",
        params![new_name, old_name],
    )?;

    tx.execute(
        "UPDATE inflow_categories SET category_name = ?1 WHERE category_name = ?2",
        params![new_name, old_name],
    )?;

    tx.execute(
        "UPDATE category_targets SET category_name = ?1, id = ?3 WHERE category_name = ?2",
        params![new_name, old_name, format!("target-{}", new_name)],
    )?;

    tx.execute(
        "UPDATE scheduled_transactions SET category = ?1 WHERE category = ?2",
        params![new_name, old_name],
    )?;

    tx.commit()?;
    Ok(ids)
}

pub fn rename_payee(conn: &Connection, old_payee: &str, new_payee: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT id FROM transactions WHERE description = ?1")?;
    let ids: Vec<String> = stmt
        .query_map(params![old_payee], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    conn.execute(
        "UPDATE transactions SET description = ?1 WHERE description = ?2",
        params![new_payee, old_payee],
    )?;

    Ok(ids)
}

/// Loads all accounts with their most recent balance.
pub fn load_accounts(conn: &Connection) -> Result<Vec<Account>> {
    let mut stmt = conn.prepare(
        "SELECT t1.account_name, t1.balance, t1.currency 
         FROM transactions t1
         INNER JOIN (
             SELECT account_name, MAX(date) as max_date
             FROM transactions
             GROUP BY account_name
         ) t2 ON t1.account_name = t2.account_name AND t1.date = t2.max_date
         GROUP BY t1.account_name
         ORDER BY t1.account_name",
    )?;

    let accounts = stmt
        .query_map([], |row| {
            Ok(Account {
                name: row.get(0)?,
                balance: decimal_from_db(row.get(1)?),
                currency: row.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(accounts)
}

pub fn load_archived_accounts(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT account_name FROM archived_accounts ORDER BY account_name")?;
    let archived = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(archived)
}

pub fn archive_account(conn: &Connection, account_name: &str) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO archived_accounts (account_name) VALUES (?1)",
        params![account_name],
    )?;
    Ok(())
}

pub fn unarchive_account(conn: &Connection, account_name: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM archived_accounts WHERE account_name = ?1",
        params![account_name],
    )?;
    Ok(())
}

fn load_order(conn: &Connection, table: &str, column: &str) -> Result<Vec<String>> {
    let sql = format!("SELECT {} FROM {} ORDER BY position", column, table);
    let mut stmt = conn.prepare(&sql)?;
    let order = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(order)
}

fn save_order(conn: &mut Connection, table: &str, column: &str, items: &[String]) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute(&format!("DELETE FROM {}", table), [])?;
    let sql = format!(
        "INSERT INTO {} ({}, position) VALUES (?1, ?2)",
        table, column
    );
    let mut stmt = tx.prepare(&sql)?;
    for (i, name) in items.iter().enumerate() {
        stmt.execute(params![name, i as i64])?;
    }
    drop(stmt);
    tx.commit()?;
    Ok(())
}

pub fn load_account_order(conn: &Connection) -> Result<Vec<String>> {
    load_order(conn, "account_order", "account_name")
}

pub fn save_account_order(conn: &mut Connection, accounts: &[String]) -> Result<()> {
    save_order(conn, "account_order", "account_name", accounts)
}

pub fn load_category_order(conn: &Connection) -> Result<Vec<String>> {
    load_order(conn, "category_order", "category_name")
}

pub fn save_category_order(conn: &mut Connection, categories: &[String]) -> Result<()> {
    save_order(conn, "category_order", "category_name", categories)
}

pub fn load_all_budgets(conn: &Connection) -> Result<HashMap<String, HashMap<String, Decimal>>> {
    let mut stmt = conn.prepare("SELECT month, category_name, amount FROM budget_allowances")?;
    let mut result: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            decimal_from_db(row.get(2)?),
        ))
    })?;
    for row in rows {
        let (month, category, amount) = row?;
        result.entry(month).or_default().insert(category, amount);
    }
    Ok(result)
}

/// Saves a budget amount for a category in a specific month.
pub fn save_budget(conn: &Connection, category: &str, month: &str, amount: Decimal) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO budget_allowances (category_name, month, amount) VALUES (?1, ?2, ?3)",
        params![category, month, decimal_to_db(amount)],
    )?;
    Ok(())
}

pub fn delete_budget(conn: &Connection, category: &str, month: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM budget_allowances WHERE category_name = ?1 AND month = ?2",
        params![category, month],
    )?;
    Ok(())
}

pub fn load_hidden_categories(conn: &Connection) -> Result<Vec<String>> {
    load_string_set(conn, "hidden_categories", "category_name")
}

pub fn hide_category(conn: &Connection, category: &str) -> Result<()> {
    add_to_string_set(conn, "hidden_categories", "category_name", category)
}

pub fn unhide_category(conn: &Connection, category: &str) -> Result<()> {
    remove_from_string_set(conn, "hidden_categories", "category_name", category)
}

pub fn load_ignored_categories(conn: &Connection) -> Result<Vec<String>> {
    load_string_set(conn, "ignored_categories", "category_name")
}

pub fn ignore_category(conn: &Connection, category: &str) -> Result<()> {
    add_to_string_set(conn, "ignored_categories", "category_name", category)
}

pub fn unignore_category(conn: &Connection, category: &str) -> Result<()> {
    remove_from_string_set(conn, "ignored_categories", "category_name", category)
}

pub fn load_inflow_categories(conn: &Connection) -> Result<Vec<String>> {
    load_string_set(conn, "inflow_categories", "category_name")
}

pub fn add_inflow_category(conn: &Connection, category: &str) -> Result<()> {
    add_to_string_set(conn, "inflow_categories", "category_name", category)
}

pub fn remove_inflow_category(conn: &Connection, category: &str) -> Result<()> {
    remove_from_string_set(conn, "inflow_categories", "category_name", category)
}

/// Loads all scheduled transactions, ordered by next date.
pub fn load_scheduled_transactions(conn: &Connection) -> Result<Vec<ScheduledTransaction>> {
    let mut stmt = conn.prepare(
        "SELECT id, description, category, amount, currency, recurrence, next_date, created_at
         FROM scheduled_transactions ORDER BY next_date ASC",
    )?;

    let schedules = stmt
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
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(schedules)
}

/// Inserts or replaces a scheduled transaction.
pub fn save_scheduled_transaction(
    conn: &Connection,
    schedule: &ScheduledTransaction,
) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO scheduled_transactions
         (id, description, category, amount, currency, recurrence, next_date, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            schedule.id,
            schedule.description,
            schedule.category,
            decimal_to_db(schedule.amount),
            schedule.currency,
            schedule.recurrence.to_db_string(),
            schedule.next_date,
            schedule.created_at
        ],
    )?;
    Ok(())
}

pub fn delete_scheduled_transaction(conn: &Connection, id: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM scheduled_transactions WHERE id = ?1",
        params![id],
    )?;
    Ok(())
}

pub fn rename_schedule_payee(
    conn: &Connection,
    old_payee: &str,
    new_payee: &str,
) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT id FROM scheduled_transactions WHERE description = ?1")?;
    let ids: Vec<String> = stmt
        .query_map(params![old_payee], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    conn.execute(
        "UPDATE scheduled_transactions SET description = ?1 WHERE description = ?2",
        params![new_payee, old_payee],
    )?;

    Ok(ids)
}

pub fn update_schedule_next_date(conn: &Connection, id: &str, next_date: &str) -> Result<()> {
    conn.execute(
        "UPDATE scheduled_transactions SET next_date = ?1 WHERE id = ?2",
        params![next_date, id],
    )?;
    Ok(())
}

pub fn save_schedule_match(
    conn: &Connection,
    schedule_id: &str,
    transaction_id: &str,
) -> Result<()> {
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT OR IGNORE INTO schedule_matches (schedule_id, transaction_id, matched_at)
         VALUES (?1, ?2, ?3)",
        params![schedule_id, transaction_id, now],
    )?;
    Ok(())
}

pub fn get_candidate_transactions(
    conn: &Connection,
    schedule: &ScheduledTransaction,
) -> Result<Vec<Transaction>> {
    let amount_f64 = decimal_to_db(schedule.amount);
    let amount_tolerance = (amount_f64.abs() * 0.1).max(1.0);
    let min_amount = amount_f64 - amount_tolerance;
    let max_amount = amount_f64 + amount_tolerance;

    let mut stmt = conn.prepare(
        "SELECT t.id, t.account_name, t.date, t.description, t.category_name, t.user_category, t.amount, t.balance, t.currency, t.cleared, t.next_month
         FROM transactions t
         LEFT JOIN schedule_matches sm ON t.id = sm.transaction_id AND sm.schedule_id = ?1
         LEFT JOIN archived_accounts aa ON t.account_name = aa.account_name
         WHERE sm.transaction_id IS NULL
           AND aa.account_name IS NULL
           AND t.amount BETWEEN ?2 AND ?3
         ORDER BY ABS(julianday(t.date) - julianday(?4)) ASC
         LIMIT 50"
    )?;

    let transactions = stmt
        .query_map(
            params![schedule.id, min_amount, max_amount, schedule.next_date],
            row_to_transaction,
        )?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(transactions)
}

pub fn set_transaction_cleared(
    conn: &Connection,
    transaction_id: &str,
    cleared: bool,
) -> Result<()> {
    conn.execute(
        "UPDATE transactions SET cleared = ?1 WHERE id = ?2",
        params![cleared as i32, transaction_id],
    )?;
    Ok(())
}

pub fn set_transactions_cleared_bulk(conn: &Connection, ids: &[&str], cleared: bool) -> Result<()> {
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
    conn.execute(&sql, rusqlite::params_from_iter(params))?;
    Ok(())
}

pub fn set_transaction_next_month(
    conn: &Connection,
    transaction_id: &str,
    next_month: bool,
) -> Result<()> {
    conn.execute(
        "UPDATE transactions SET next_month = ?1 WHERE id = ?2",
        params![next_month as i32, transaction_id],
    )?;
    Ok(())
}

pub fn set_transactions_next_month_bulk(
    conn: &Connection,
    ids: &[&str],
    next_month: bool,
) -> Result<()> {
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
    conn.execute(&sql, rusqlite::params_from_iter(params))?;
    Ok(())
}

/// Loads all savings targets for categories.
pub fn load_category_targets(conn: &Connection) -> Result<Vec<CategoryTarget>> {
    let mut stmt = conn.prepare(
        "SELECT id, category_name, target_amount, target_date, saved_amount, created_at
         FROM category_targets ORDER BY target_date ASC",
    )?;

    let targets = stmt
        .query_map([], |row| {
            Ok(CategoryTarget {
                id: row.get(0)?,
                category_name: row.get(1)?,
                target_amount: decimal_from_db(row.get(2)?),
                target_date: row.get(3)?,
                saved_amount: decimal_from_db(row.get(4)?),
                created_at: row.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(targets)
}

pub fn save_category_target(conn: &Connection, target: &CategoryTarget) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO category_targets
         (id, category_name, target_amount, target_date, saved_amount, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            target.id,
            target.category_name,
            decimal_to_db(target.target_amount),
            target.target_date,
            decimal_to_db(target.saved_amount),
            target.created_at
        ],
    )?;
    Ok(())
}

pub fn delete_category_target(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM category_targets WHERE id = ?1", params![id])?;
    Ok(())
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

pub fn load_matched_transaction_ids(
    conn: &Connection,
) -> Result<std::collections::HashSet<String>> {
    let mut stmt = conn.prepare("SELECT transaction_id FROM schedule_matches")?;
    let ids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<std::collections::HashSet<String>, _>>()?;
    Ok(ids)
}

pub fn load_ignored_recurring_suggestions(
    conn: &Connection,
) -> Result<std::collections::HashSet<String>> {
    let mut stmt = conn.prepare("SELECT suggestion_id FROM ignored_recurring_suggestions")?;
    let ids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<std::collections::HashSet<String>, _>>()?;
    Ok(ids)
}

pub fn ignore_recurring_suggestion(conn: &Connection, suggestion_id: &str) -> Result<()> {
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT OR IGNORE INTO ignored_recurring_suggestions (suggestion_id, ignored_at) VALUES (?1, ?2)",
        params![suggestion_id, now],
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

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_db(&conn).unwrap();
        conn
    }

    fn insert_test_transaction(conn: &Connection, id: &str, category: Option<&str>) {
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, reconciled, next_month)
             VALUES (?1, 'Test', '2024-01-01', 'Test', 'Original', ?2, 0, 0, 'USD', 0, 0, 0)",
            params![id, category],
        ).unwrap();
    }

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
    fn test_update_user_category_bulk_empty() {
        let conn = setup_test_db();
        let result = update_user_category_bulk(&conn, &[], "Food");
        assert!(result.is_ok());
    }

    #[test]
    fn test_update_user_category_bulk_updates_multiple() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", None);
        insert_test_transaction(&conn, "t2", None);
        insert_test_transaction(&conn, "t3", None);

        update_user_category_bulk(&conn, &["t1", "t3"], "Food").unwrap();

        let mut stmt = conn
            .prepare("SELECT user_category FROM transactions WHERE id = ?1")
            .unwrap();
        let cat1: Option<String> = stmt.query_row(["t1"], |r| r.get(0)).unwrap();
        let cat2: Option<String> = stmt.query_row(["t2"], |r| r.get(0)).unwrap();
        let cat3: Option<String> = stmt.query_row(["t3"], |r| r.get(0)).unwrap();

        assert_eq!(cat1, Some("Food".to_string()));
        assert_eq!(cat2, None);
        assert_eq!(cat3, Some("Food".to_string()));
    }

    #[test]
    fn test_set_transactions_cleared_bulk_empty() {
        let conn = setup_test_db();
        let result = set_transactions_cleared_bulk(&conn, &[], true);
        assert!(result.is_ok());
    }

    #[test]
    fn test_set_transactions_cleared_bulk_updates_multiple() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", None);
        insert_test_transaction(&conn, "t2", None);

        set_transactions_cleared_bulk(&conn, &["t1", "t2"], true).unwrap();

        let mut stmt = conn
            .prepare("SELECT cleared FROM transactions WHERE id = ?1")
            .unwrap();
        let c1: i32 = stmt.query_row(["t1"], |r| r.get(0)).unwrap();
        let c2: i32 = stmt.query_row(["t2"], |r| r.get(0)).unwrap();

        assert_eq!(c1, 1);
        assert_eq!(c2, 1);
    }

    #[test]
    fn test_set_transactions_next_month_bulk_empty() {
        let conn = setup_test_db();
        let result = set_transactions_next_month_bulk(&conn, &[], true);
        assert!(result.is_ok());
    }

    #[test]
    fn test_set_transactions_next_month_bulk_updates_multiple() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", None);
        insert_test_transaction(&conn, "t2", None);

        set_transactions_next_month_bulk(&conn, &["t1", "t2"], true).unwrap();

        let mut stmt = conn
            .prepare("SELECT next_month FROM transactions WHERE id = ?1")
            .unwrap();
        let n1: i32 = stmt.query_row(["t1"], |r| r.get(0)).unwrap();
        let n2: i32 = stmt.query_row(["t2"], |r| r.get(0)).unwrap();

        assert_eq!(n1, 1);
        assert_eq!(n2, 1);
    }

    #[test]
    fn test_set_transactions_next_month_bulk_can_unset() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", None);
        conn.execute("UPDATE transactions SET next_month = 1 WHERE id = 't1'", [])
            .unwrap();

        set_transactions_next_month_bulk(&conn, &["t1"], false).unwrap();

        let mut stmt = conn
            .prepare("SELECT next_month FROM transactions WHERE id = 't1'")
            .unwrap();
        let next_month: i32 = stmt.query_row([], |r| r.get(0)).unwrap();
        assert_eq!(next_month, 0);
    }

    #[test]
    fn test_unassign_category_returns_affected_ids() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", Some("Food"));
        insert_test_transaction(&conn, "t2", Some("Food"));
        insert_test_transaction(&conn, "t3", Some("Transport"));

        let affected = unassign_category(&conn, "Food").unwrap();

        assert_eq!(affected.len(), 2);
        assert!(affected.contains(&"t1".to_string()));
        assert!(affected.contains(&"t2".to_string()));
    }

    #[test]
    fn test_unassign_category_sets_null() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", Some("Food"));
        insert_test_transaction(&conn, "t2", Some("Transport"));

        unassign_category(&conn, "Food").unwrap();

        let mut stmt = conn
            .prepare("SELECT user_category FROM transactions WHERE id = ?1")
            .unwrap();
        let cat1: Option<String> = stmt.query_row(["t1"], |r| r.get(0)).unwrap();
        let cat2: Option<String> = stmt.query_row(["t2"], |r| r.get(0)).unwrap();

        assert_eq!(cat1, None);
        assert_eq!(cat2, Some("Transport".to_string()));
    }

    #[test]
    fn test_unassign_category_empty_result_when_no_matches() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", Some("Food"));

        let affected = unassign_category(&conn, "NonExistent").unwrap();

        assert!(affected.is_empty());
    }

    #[test]
    fn test_reassign_category_returns_affected_ids() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", Some("Food"));
        insert_test_transaction(&conn, "t2", Some("Food"));
        insert_test_transaction(&conn, "t3", Some("Transport"));

        let affected = reassign_category(&conn, "Food", "Groceries").unwrap();

        assert_eq!(affected.len(), 2);
        assert!(affected.contains(&"t1".to_string()));
        assert!(affected.contains(&"t2".to_string()));
    }

    #[test]
    fn test_reassign_category_updates_category() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", Some("Food"));
        insert_test_transaction(&conn, "t2", Some("Transport"));

        reassign_category(&conn, "Food", "Groceries").unwrap();

        let mut stmt = conn
            .prepare("SELECT user_category FROM transactions WHERE id = ?1")
            .unwrap();
        let cat1: Option<String> = stmt.query_row(["t1"], |r| r.get(0)).unwrap();
        let cat2: Option<String> = stmt.query_row(["t2"], |r| r.get(0)).unwrap();

        assert_eq!(cat1, Some("Groceries".to_string()));
        assert_eq!(cat2, Some("Transport".to_string()));
    }

    #[test]
    fn test_reassign_category_empty_result_when_no_matches() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", Some("Food"));

        let affected = reassign_category(&conn, "NonExistent", "Other").unwrap();

        assert!(affected.is_empty());
    }

    #[test]
    fn test_rename_category_returns_affected_ids() {
        let mut conn = setup_test_db();
        insert_test_transaction(&conn, "t1", Some("Food"));
        insert_test_transaction(&conn, "t2", Some("Food"));
        insert_test_transaction(&conn, "t3", Some("Transport"));

        let affected = rename_category(&mut conn, "Food", "Groceries").unwrap();

        assert_eq!(affected.len(), 2);
        assert!(affected.contains(&"t1".to_string()));
        assert!(affected.contains(&"t2".to_string()));
    }

    #[test]
    fn test_rename_category_updates_transactions() {
        let mut conn = setup_test_db();
        insert_test_transaction(&conn, "t1", Some("Food"));
        insert_test_transaction(&conn, "t2", Some("Transport"));

        rename_category(&mut conn, "Food", "Groceries").unwrap();

        let mut stmt = conn
            .prepare("SELECT user_category FROM transactions WHERE id = ?1")
            .unwrap();
        let cat1: Option<String> = stmt.query_row(["t1"], |r| r.get(0)).unwrap();
        let cat2: Option<String> = stmt.query_row(["t2"], |r| r.get(0)).unwrap();

        assert_eq!(cat1, Some("Groceries".to_string()));
        assert_eq!(cat2, Some("Transport".to_string()));
    }

    #[test]
    fn test_rename_category_updates_budget_allowances() {
        let mut conn = setup_test_db();
        conn.execute(
            "INSERT INTO budget_allowances (category_name, month, amount) VALUES ('Food', '2025-01', 100.0)",
            [],
        ).unwrap();

        rename_category(&mut conn, "Food", "Groceries").unwrap();

        let mut stmt = conn
            .prepare("SELECT category_name FROM budget_allowances WHERE month = '2025-01'")
            .unwrap();
        let cat: String = stmt.query_row([], |r| r.get(0)).unwrap();
        assert_eq!(cat, "Groceries");
    }

    #[test]
    fn test_rename_category_updates_category_order() {
        let mut conn = setup_test_db();
        conn.execute(
            "INSERT INTO category_order (category_name, position) VALUES ('Food', 0)",
            [],
        )
        .unwrap();

        rename_category(&mut conn, "Food", "Groceries").unwrap();

        let mut stmt = conn
            .prepare("SELECT category_name FROM category_order WHERE position = 0")
            .unwrap();
        let cat: String = stmt.query_row([], |r| r.get(0)).unwrap();
        assert_eq!(cat, "Groceries");
    }

    #[test]
    fn test_rename_payee_returns_affected_ids() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, reconciled, next_month)
             VALUES ('t1', 'Test', '2024-01-01', 'NETTO', 'Food', 0, 0, 'USD', 0, 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, reconciled, next_month)
             VALUES ('t2', 'Test', '2024-01-02', 'NETTO', 'Food', 0, 0, 'USD', 0, 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, reconciled, next_month)
             VALUES ('t3', 'Test', '2024-01-03', 'LIDL', 'Food', 0, 0, 'USD', 0, 0, 0)",
            [],
        ).unwrap();

        let affected = rename_payee(&conn, "NETTO", "Netto Store").unwrap();

        assert_eq!(affected.len(), 2);
        assert!(affected.contains(&"t1".to_string()));
        assert!(affected.contains(&"t2".to_string()));
    }

    #[test]
    fn test_rename_payee_updates_description() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, reconciled, next_month)
             VALUES ('t1', 'Test', '2024-01-01', 'NETTO', 'Food', 0, 0, 'USD', 0, 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, reconciled, next_month)
             VALUES ('t2', 'Test', '2024-01-02', 'LIDL', 'Food', 0, 0, 'USD', 0, 0, 0)",
            [],
        ).unwrap();

        rename_payee(&conn, "NETTO", "Netto Store").unwrap();

        let mut stmt = conn
            .prepare("SELECT description FROM transactions WHERE id = ?1")
            .unwrap();
        let desc1: String = stmt.query_row(["t1"], |r| r.get(0)).unwrap();
        let desc2: String = stmt.query_row(["t2"], |r| r.get(0)).unwrap();

        assert_eq!(desc1, "Netto Store");
        assert_eq!(desc2, "LIDL");
    }

    #[test]
    fn test_rename_schedule_payee_returns_affected_ids() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO scheduled_transactions (id, description, category, amount, currency, recurrence, next_date, created_at)
             VALUES ('s1', 'Netflix', 'Entertainment', -15.99, 'USD', 'monthly:1', '2025-02-01', '2025-01-01')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO scheduled_transactions (id, description, category, amount, currency, recurrence, next_date, created_at)
             VALUES ('s2', 'Netflix', 'Entertainment', -15.99, 'USD', 'monthly:1', '2025-02-01', '2025-01-01')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO scheduled_transactions (id, description, category, amount, currency, recurrence, next_date, created_at)
             VALUES ('s3', 'Spotify', 'Entertainment', -9.99, 'USD', 'monthly:1', '2025-02-01', '2025-01-01')",
            [],
        ).unwrap();

        let affected = rename_schedule_payee(&conn, "Netflix", "Netflix Subscription").unwrap();

        assert_eq!(affected.len(), 2);
        assert!(affected.contains(&"s1".to_string()));
        assert!(affected.contains(&"s2".to_string()));
    }

    #[test]
    fn test_rename_schedule_payee_updates_description() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO scheduled_transactions (id, description, category, amount, currency, recurrence, next_date, created_at)
             VALUES ('s1', 'Netflix', 'Entertainment', -15.99, 'USD', 'monthly:1', '2025-02-01', '2025-01-01')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO scheduled_transactions (id, description, category, amount, currency, recurrence, next_date, created_at)
             VALUES ('s2', 'Spotify', 'Entertainment', -9.99, 'USD', 'monthly:1', '2025-02-01', '2025-01-01')",
            [],
        ).unwrap();

        rename_schedule_payee(&conn, "Netflix", "Netflix Subscription").unwrap();

        let mut stmt = conn
            .prepare("SELECT description FROM scheduled_transactions WHERE id = ?1")
            .unwrap();
        let desc1: String = stmt.query_row(["s1"], |r| r.get(0)).unwrap();
        let desc2: String = stmt.query_row(["s2"], |r| r.get(0)).unwrap();

        assert_eq!(desc1, "Netflix Subscription");
        assert_eq!(desc2, "Spotify");
    }

    #[test]
    fn test_load_accounts_returns_most_recent_balance() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month)
             VALUES ('t1', 'Checking', '2024-01-01', 'Old', 'Cat', -100, 1000, 'USD', 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month)
             VALUES ('t2', 'Checking', '2024-01-15', 'New', 'Cat', -50, 950, 'USD', 0, 0)",
            [],
        ).unwrap();

        let accounts = load_accounts(&conn).unwrap();

        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].name, "Checking");
        assert_eq!(accounts[0].balance, Decimal::from(950));
    }

    #[test]
    fn test_load_accounts_multiple_accounts() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month)
             VALUES ('t1', 'Checking', '2024-01-15', 'Test', 'Cat', -100, 500, 'USD', 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month)
             VALUES ('t2', 'Savings', '2024-01-10', 'Test', 'Cat', 0, 2000, 'USD', 0, 0)",
            [],
        ).unwrap();

        let accounts = load_accounts(&conn).unwrap();

        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].name, "Checking");
        assert_eq!(accounts[0].balance, Decimal::from(500));
        assert_eq!(accounts[1].name, "Savings");
        assert_eq!(accounts[1].balance, Decimal::from(2000));
    }

    #[test]
    fn test_load_accounts_same_date_multiple_transactions() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month)
             VALUES ('t1', 'Checking', '2024-01-15', 'First', 'Cat', -100, 900, 'USD', 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month)
             VALUES ('t2', 'Checking', '2024-01-15', 'Second', 'Cat', -50, 850, 'USD', 0, 0)",
            [],
        ).unwrap();

        let accounts = load_accounts(&conn).unwrap();

        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].name, "Checking");
    }

    #[test]
    fn test_load_accounts_empty_database() {
        let conn = setup_test_db();

        let accounts = load_accounts(&conn).unwrap();

        assert!(accounts.is_empty());
    }
}
