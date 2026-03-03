use color_eyre::Result;
use rusqlite::Connection;

use crate::models::Account;

pub fn load_accounts(conn: &Connection) -> Result<Vec<Account>> {
    Ok(shellout_core::db::load_accounts(conn)?)
}

pub fn load_archived_accounts(conn: &Connection) -> Result<Vec<String>> {
    Ok(shellout_core::db::load_archived_accounts(conn)?)
}

pub fn archive_account(conn: &Connection, account_name: &str) -> Result<()> {
    shellout_core::db::archive_account(conn, account_name)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn unarchive_account(conn: &Connection, account_name: &str) -> Result<()> {
    shellout_core::db::unarchive_account(conn, account_name)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

pub fn load_account_order(conn: &Connection) -> Result<Vec<String>> {
    Ok(shellout_core::db::load_account_order(conn)?)
}

pub fn save_account_order(conn: &Connection, accounts: &[String]) -> Result<()> {
    shellout_core::db::save_account_order(conn, accounts)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}
