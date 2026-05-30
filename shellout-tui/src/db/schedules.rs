use color_eyre::Result;
use rusqlite::Connection;

use crate::models::ScheduledTransaction;
#[cfg(test)]
use crate::models::Transaction;

pub fn load_scheduled_transactions(conn: &Connection) -> Result<Vec<ScheduledTransaction>> {
    Ok(shellout_core::db::load_scheduled_transactions(conn)?)
}

pub fn save_scheduled_transaction(
    conn: &Connection,
    schedule: &ScheduledTransaction,
) -> Result<()> {
    shellout_core::db::save_scheduled_transaction(conn, schedule)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn delete_scheduled_transaction(conn: &Connection, id: &str) -> Result<()> {
    shellout_core::db::delete_scheduled_transaction(conn, id)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn rename_schedule_payee(
    conn: &Connection,
    old_payee: &str,
    new_payee: &str,
) -> Result<Vec<String>> {
    shellout_core::db::rename_schedule_payee(conn, old_payee, new_payee)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn update_schedule_next_date(conn: &Connection, id: &str, next_date: &str) -> Result<()> {
    shellout_core::db::update_schedule_next_date(conn, id, next_date)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn save_schedule_match(
    conn: &Connection,
    schedule_id: &str,
    transaction_id: &str,
) -> Result<()> {
    shellout_core::db::save_schedule_match(conn, schedule_id, transaction_id)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

/// Test-only convenience wrapper around
/// [`shellout_core::db::get_candidate_transactions`] that surfaces the
/// `DbError` as `color_eyre::Report`. No production caller — the
/// schedule-match UI uses the shellout-core function directly.
#[cfg(test)]
pub fn get_candidate_transactions(
    conn: &Connection,
    schedule: &ScheduledTransaction,
) -> Result<Vec<Transaction>> {
    Ok(shellout_core::db::get_candidate_transactions(
        conn, schedule,
    )?)
}

pub fn load_matched_transaction_ids(
    conn: &Connection,
) -> Result<std::collections::HashSet<String>> {
    Ok(shellout_core::db::load_matched_transaction_ids(conn)?)
}

pub fn load_ignored_recurring_suggestions(
    conn: &Connection,
) -> Result<std::collections::HashSet<String>> {
    Ok(shellout_core::db::load_ignored_recurring_suggestions(conn)?)
}

pub fn ignore_recurring_suggestion(conn: &Connection, suggestion_id: &str) -> Result<()> {
    shellout_core::db::ignore_recurring_suggestion(conn, suggestion_id)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

#[cfg(test)]
mod tests;
