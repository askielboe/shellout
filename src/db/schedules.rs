use color_eyre::Result;
use rusqlite::{Connection, params};

use crate::models::{Recurrence, ScheduledTransaction, Transaction};

use super::helpers::{decimal_from_db, decimal_to_db, row_to_transaction};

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
