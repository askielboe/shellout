use super::*;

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
    let _ = conn.execute("ALTER TABLE transactions ADD COLUMN notes TEXT", []);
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
