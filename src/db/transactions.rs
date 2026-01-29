use std::path::PathBuf;

use color_eyre::Result;
use rusqlite::{Connection, params};

use crate::models::{JsonTransaction, Transaction};

use super::helpers::{decimal_to_db, make_placeholders, row_to_transaction};

pub fn import_transactions(conn: &Connection, path: &PathBuf) -> Result<(usize, usize)> {
    let content = std::fs::read_to_string(path)?;
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let json_transactions: Vec<JsonTransaction> = serde_json::from_str(content)?;

    let mut imported = 0;
    let mut skipped = 0;

    for jt in json_transactions {
        let t = jt.into_transaction();
        let amount_f64 = decimal_to_db(t.amount);
        let balance_f64 = decimal_to_db(t.balance);
        let result = conn.execute(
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

    Ok((imported, skipped))
}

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
        "SELECT DISTINCT description FROM transactions WHERE description != '' ORDER BY description",
    )?;
    let payees = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(payees)
}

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
