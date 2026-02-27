mod helpers;

pub mod accounts;
pub mod budgets;
pub mod schedules;
pub mod settings;
pub mod transactions;

pub use accounts::*;
pub use budgets::*;
pub use schedules::*;
pub use settings::*;
pub use transactions::*;

use std::path::PathBuf;

use color_eyre::Result;
use directories::ProjectDirs;
use rusqlite::{Connection, params};

pub fn get_db_path() -> Result<PathBuf> {
    let proj_dirs = ProjectDirs::from("", "", "shellout")
        .ok_or_else(|| color_eyre::eyre::eyre!("Could not determine data directory"))?;
    let data_dir = proj_dirs.data_dir();
    std::fs::create_dir_all(data_dir)?;
    Ok(data_dir.join("transactions.db"))
}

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
    conn.execute(
        "CREATE TABLE IF NOT EXISTS sync_state (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        )",
        [],
    )?;
    Ok(())
}

/// Renames a category across all tables in the database.
/// This is a cross-domain operation that touches 8 tables.
pub fn rename_category(conn: &Connection, old_name: &str, new_name: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT id FROM transactions WHERE user_category = ?1")?;
    let ids: Vec<String> = stmt
        .query_map(params![old_name], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    conn.execute(
        "UPDATE transactions SET user_category = ?1 WHERE user_category = ?2",
        params![new_name, old_name],
    )?;

    conn.execute(
        "UPDATE category_order SET category_name = ?1 WHERE category_name = ?2",
        params![new_name, old_name],
    )?;

    conn.execute(
        "UPDATE budget_allowances SET category_name = ?1 WHERE category_name = ?2",
        params![new_name, old_name],
    )?;

    conn.execute(
        "UPDATE hidden_categories SET category_name = ?1 WHERE category_name = ?2",
        params![new_name, old_name],
    )?;

    conn.execute(
        "UPDATE ignored_categories SET category_name = ?1 WHERE category_name = ?2",
        params![new_name, old_name],
    )?;

    conn.execute(
        "UPDATE inflow_categories SET category_name = ?1 WHERE category_name = ?2",
        params![new_name, old_name],
    )?;

    conn.execute(
        "UPDATE category_targets SET category_name = ?1, id = ?3 WHERE category_name = ?2",
        params![new_name, old_name, format!("target-{}", new_name)],
    )?;

    conn.execute(
        "UPDATE scheduled_transactions SET category = ?1 WHERE category = ?2",
        params![new_name, old_name],
    )?;

    Ok(ids)
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;

    use super::helpers::make_placeholders;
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
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", Some("Food"));
        insert_test_transaction(&conn, "t2", Some("Food"));
        insert_test_transaction(&conn, "t3", Some("Transport"));

        let affected = rename_category(&conn, "Food", "Groceries").unwrap();

        assert_eq!(affected.len(), 2);
        assert!(affected.contains(&"t1".to_string()));
        assert!(affected.contains(&"t2".to_string()));
    }

    #[test]
    fn test_rename_category_updates_transactions() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", Some("Food"));
        insert_test_transaction(&conn, "t2", Some("Transport"));

        rename_category(&conn, "Food", "Groceries").unwrap();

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
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO budget_allowances (category_name, month, amount) VALUES ('Food', '2025-01', 100.0)",
            [],
        ).unwrap();

        rename_category(&conn, "Food", "Groceries").unwrap();

        let mut stmt = conn
            .prepare("SELECT category_name FROM budget_allowances WHERE month = '2025-01'")
            .unwrap();
        let cat: String = stmt.query_row([], |r| r.get(0)).unwrap();
        assert_eq!(cat, "Groceries");
    }

    #[test]
    fn test_rename_category_updates_category_order() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO category_order (category_name, position) VALUES ('Food', 0)",
            [],
        )
        .unwrap();

        rename_category(&conn, "Food", "Groceries").unwrap();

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
