use color_eyre::Result;
use rusqlite::{Connection, params};

use crate::models::Account;

use super::helpers::save_order;

pub fn load_accounts(conn: &Connection) -> Result<Vec<Account>> {
    Ok(shellout_core::db::load_accounts(conn)?)
}

pub fn load_archived_accounts(conn: &Connection) -> Result<Vec<String>> {
    Ok(shellout_core::db::load_archived_accounts(conn)?)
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

pub fn load_account_order(conn: &Connection) -> Result<Vec<String>> {
    Ok(shellout_core::db::load_account_order(conn)?)
}

pub fn save_account_order(conn: &Connection, accounts: &[String]) -> Result<()> {
    save_order(conn, "account_order", "account_name", accounts)
}
