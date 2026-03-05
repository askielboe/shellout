use color_eyre::Result;
use rusqlite::Connection;

use crate::models::Transaction;

pub fn load_transactions(conn: &Connection) -> Result<Vec<Transaction>> {
    Ok(shellout_core::db::load_all_transactions(conn)?)
}

pub fn update_user_category(conn: &Connection, transaction_id: &str, category: &str) -> Result<()> {
    shellout_core::db::update_user_category(conn, transaction_id, category)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn update_user_category_bulk(conn: &Connection, ids: &[&str], category: &str) -> Result<()> {
    shellout_core::db::update_user_category_bulk(conn, ids, category)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn unassign_category(conn: &Connection, category: &str) -> Result<Vec<String>> {
    shellout_core::db::unassign_category(conn, category).map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn reassign_category(
    conn: &Connection,
    old_category: &str,
    new_category: &str,
) -> Result<Vec<String>> {
    shellout_core::db::reassign_category(conn, old_category, new_category)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn rename_payee(conn: &Connection, old_payee: &str, new_payee: &str) -> Result<Vec<String>> {
    shellout_core::db::rename_payee(conn, old_payee, new_payee)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn set_transaction_cleared(
    conn: &Connection,
    transaction_id: &str,
    cleared: bool,
) -> Result<()> {
    shellout_core::db::set_transaction_cleared(conn, transaction_id, cleared)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn set_transactions_cleared_bulk(conn: &Connection, ids: &[&str], cleared: bool) -> Result<()> {
    shellout_core::db::set_transactions_cleared_bulk(conn, ids, cleared)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn set_transaction_next_month(
    conn: &Connection,
    transaction_id: &str,
    next_month: bool,
) -> Result<()> {
    shellout_core::db::set_transaction_next_month(conn, transaction_id, next_month)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn set_transactions_next_month_bulk(
    conn: &Connection,
    ids: &[&str],
    next_month: bool,
) -> Result<()> {
    shellout_core::db::set_transactions_next_month_bulk(conn, ids, next_month)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn set_transaction_notes(
    conn: &Connection,
    transaction_id: &str,
    notes: Option<&str>,
) -> Result<()> {
    shellout_core::db::set_transaction_notes(conn, transaction_id, notes)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}
