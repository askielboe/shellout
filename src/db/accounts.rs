use color_eyre::Result;
use rusqlite::{Connection, params};

use crate::models::Account;

use super::helpers::{decimal_from_db, load_order, save_order};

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

pub fn load_account_order(conn: &Connection) -> Result<Vec<String>> {
    load_order(conn, "account_order", "account_name")
}

pub fn save_account_order(conn: &Connection, accounts: &[String]) -> Result<()> {
    save_order(conn, "account_order", "account_name", accounts)
}
