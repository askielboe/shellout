
use super::*;
use rust_decimal_macros::dec;

/// Minimal schema for testing — only the tables our queries touch.
fn init_test_db(conn: &Connection) {
    conn.execute_batch(
        "
            CREATE TABLE transactions (
                id TEXT PRIMARY KEY,
                account_name TEXT NOT NULL,
                date TEXT NOT NULL,
                description TEXT NOT NULL,
                category_name TEXT NOT NULL,
                user_category TEXT,
                amount REAL NOT NULL,
                balance REAL NOT NULL,
                currency TEXT NOT NULL,
                cleared INTEGER NOT NULL DEFAULT 0,
                next_month INTEGER NOT NULL DEFAULT 0,
                notes TEXT
            );
            CREATE TABLE archived_accounts (
                account_name TEXT PRIMARY KEY
            );
            CREATE TABLE budget_allowances (
                category_name TEXT NOT NULL,
                month TEXT NOT NULL,
                amount REAL NOT NULL,
                PRIMARY KEY (category_name, month)
            );
            CREATE TABLE scheduled_transactions (
                id TEXT PRIMARY KEY,
                description TEXT NOT NULL,
                category TEXT NOT NULL,
                amount REAL NOT NULL,
                currency TEXT NOT NULL DEFAULT 'DKK',
                recurrence TEXT NOT NULL,
                next_date TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE category_targets (
                id TEXT PRIMARY KEY,
                category_name TEXT NOT NULL,
                target_amount REAL NOT NULL,
                target_date TEXT NOT NULL,
                saved_amount REAL NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                recurrence TEXT
            );
            CREATE TABLE category_order (
                category_name TEXT PRIMARY KEY,
                position INTEGER NOT NULL
            );
            CREATE TABLE hidden_categories (
                category_name TEXT PRIMARY KEY
            );
            CREATE TABLE ignored_categories (
                category_name TEXT PRIMARY KEY
            );
            CREATE TABLE inflow_categories (
                category_name TEXT PRIMARY KEY
            );
            CREATE TABLE settings (
                key TEXT PRIMARY KEY,
                value INTEGER NOT NULL DEFAULT 0,
                text_value TEXT
            );
            CREATE TABLE account_order (
                account_name TEXT PRIMARY KEY,
                position INTEGER NOT NULL
            );
            CREATE TABLE schedule_matches (
                schedule_id TEXT NOT NULL,
                transaction_id TEXT NOT NULL,
                matched_at TEXT NOT NULL,
                PRIMARY KEY (schedule_id, transaction_id)
            );
            CREATE TABLE ignored_recurring_suggestions (
                suggestion_id TEXT PRIMARY KEY,
                ignored_at TEXT NOT NULL
            );
            ",
    )
    .unwrap();
}

fn setup_test_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    init_test_db(&conn);
    conn
}

fn insert_tx(conn: &Connection, id: &str, account: &str, date: &str, amount: f64) {
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES (?1, ?2, ?3, 'Test', 'Food', ?4, 0, 'DKK', 0, 0)",
            rusqlite::params![id, account, date, amount],
        )
        .unwrap();
}

// -- load_transactions tests --

#[test]
fn test_load_transactions_returns_all() {
    let conn = setup_test_db();
    insert_tx(&conn, "t1", "Checking", "2025-06-01", -100.0);
    insert_tx(&conn, "t2", "Checking", "2025-06-15", -50.0);

    let txs = load_transactions(&conn, &[]).unwrap();
    assert_eq!(txs.len(), 2);
    // Sorted by date DESC, id DESC
    assert_eq!(txs[0].id, "t2");
    assert_eq!(txs[1].id, "t1");
}

#[test]
fn test_load_transactions_excludes_archived() {
    let conn = setup_test_db();
    insert_tx(&conn, "t1", "Checking", "2025-06-01", -100.0);
    insert_tx(&conn, "t2", "OldAccount", "2025-06-01", -50.0);

    let archived = vec!["OldAccount".to_string()];
    let txs = load_transactions(&conn, &archived).unwrap();
    assert_eq!(txs.len(), 1);
    assert_eq!(txs[0].id, "t1");
}

#[test]
fn test_load_transactions_parses_fields() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-15', 'Grocery', 'Shopping', 'Food', -50.25, 1000.0, 'DKK', 1, 0)",
            [],
        ).unwrap();

    let txs = load_transactions(&conn, &[]).unwrap();
    assert_eq!(txs.len(), 1);
    let t = &txs[0];
    assert_eq!(t.id, "t1");
    assert_eq!(t.account_name, "Checking");
    assert_eq!(t.date, "2025-06-15");
    assert_eq!(t.description, "Grocery");
    assert_eq!(t.category_name, "Shopping");
    assert_eq!(t.user_category, Some("Food".to_string()));
    assert_eq!(t.amount, dec!(-50.25));
    assert_eq!(t.balance, dec!(1000));
    assert_eq!(t.currency, "DKK");
    assert!(t.cleared);
    assert!(!t.next_month);
}

// -- load_all_transactions tests --

#[test]
fn test_load_all_transactions_includes_archived() {
    let conn = setup_test_db();
    insert_tx(&conn, "t1", "Checking", "2025-06-01", -100.0);
    insert_tx(&conn, "t2", "OldAccount", "2025-06-01", -50.0);
    conn.execute(
        "INSERT INTO archived_accounts (account_name) VALUES ('OldAccount')",
        [],
    )
    .unwrap();

    let txs = load_all_transactions(&conn).unwrap();
    assert_eq!(txs.len(), 2);
}

// -- load_categories tests --

#[test]
fn test_load_categories_from_transactions_and_order() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-01', 'Test', 'Food', 'Groceries', -50, 0, 'DKK', 0, 0)",
            [],
        ).unwrap();
    conn.execute(
        "INSERT INTO category_order (category_name, position) VALUES ('Transport', 0)",
        [],
    )
    .unwrap();

    let categories = load_categories(&conn).unwrap();
    assert!(categories.contains(&"Food".to_string()));
    assert!(categories.contains(&"Groceries".to_string()));
    assert!(categories.contains(&"Transport".to_string()));
}

#[test]
fn test_load_categories_excludes_headers() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO category_order (category_name, position) VALUES ('=Bills', 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO category_order (category_name, position) VALUES ('Rent', 1)",
        [],
    )
    .unwrap();

    let categories = load_categories(&conn).unwrap();
    assert!(!categories.contains(&"=Bills".to_string()));
    assert!(categories.contains(&"Rent".to_string()));
}

// -- load_payees tests --

#[test]
fn test_load_payees() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-01', 'Netto', 'Food', -50, 0, 'DKK', 0, 0)",
            [],
        ).unwrap();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t2', 'Checking', '2025-06-02', 'Aldi', 'Food', -30, 0, 'DKK', 0, 0)",
            [],
        ).unwrap();

    let payees = load_payees(&conn).unwrap();
    assert_eq!(payees, vec!["Aldi", "Netto"]);
}

// -- load_all_budgets tests --

#[test]
fn test_load_all_budgets_empty() {
    let conn = setup_test_db();
    let budgets = load_all_budgets(&conn).unwrap();
    assert!(budgets.is_empty());
}

#[test]
fn test_load_all_budgets_returns_data() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO budget_allowances (month, category_name, amount) VALUES ('2025-06', 'Food', 500.0)",
            [],
        ).unwrap();
    conn.execute(
            "INSERT INTO budget_allowances (month, category_name, amount) VALUES ('2025-06', 'Transport', 200.0)",
            [],
        ).unwrap();

    let budgets = load_all_budgets(&conn).unwrap();
    assert_eq!(budgets.len(), 1);
    assert_eq!(budgets["2025-06"]["Food"], dec!(500));
    assert_eq!(budgets["2025-06"]["Transport"], dec!(200));
}

// -- load_scheduled_transactions tests --

#[test]
fn test_load_scheduled_transactions_empty() {
    let conn = setup_test_db();
    let schedules = load_scheduled_transactions(&conn).unwrap();
    assert!(schedules.is_empty());
}

#[test]
fn test_load_scheduled_transactions_parses_recurrence() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO scheduled_transactions (id, description, category, amount, currency, recurrence, next_date, created_at) \
             VALUES ('s1', 'Netflix', 'Entertainment', -15.99, 'DKK', 'monthly_1', '2025-06-01', '2025-01-01')",
            [],
        ).unwrap();

    let schedules = load_scheduled_transactions(&conn).unwrap();
    assert_eq!(schedules.len(), 1);
    assert_eq!(schedules[0].recurrence, Recurrence::Monthly(1));
    assert_eq!(schedules[0].amount, dec!(-15.99));
}

// -- load_category_targets tests --

#[test]
fn test_load_category_targets_empty() {
    let conn = setup_test_db();
    let targets = load_category_targets(&conn).unwrap();
    assert!(targets.is_empty());
}

#[test]
fn test_load_category_targets_with_recurrence() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO category_targets (id, category_name, target_amount, target_date, saved_amount, created_at, recurrence) \
             VALUES ('t1', 'Rent', 1500, '2025-06', 0, '2025-01-01', 'monthly_1')",
            [],
        ).unwrap();

    let targets = load_category_targets(&conn).unwrap();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].recurrence, Some(Recurrence::Monthly(1)));
}

// -- load_category_order tests --

#[test]
fn test_load_category_order_empty() {
    let conn = setup_test_db();
    let order = load_category_order(&conn).unwrap();
    assert!(order.is_empty());
}

#[test]
fn test_load_category_order_returns_ordered() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO category_order (category_name, position) VALUES ('=Bills', 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO category_order (category_name, position) VALUES ('Rent', 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO category_order (category_name, position) VALUES ('Food', 2)",
        [],
    )
    .unwrap();

    let order = load_category_order(&conn).unwrap();
    assert_eq!(order, vec!["=Bills", "Rent", "Food"]);
}

// -- load_account_order tests --

#[test]
fn test_load_account_order_empty() {
    let conn = setup_test_db();
    let order = load_account_order(&conn).unwrap();
    assert!(order.is_empty());
}

#[test]
fn test_load_account_order_returns_ordered() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO account_order (account_name, position) VALUES ('Checking', 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO account_order (account_name, position) VALUES ('Savings', 1)",
        [],
    )
    .unwrap();

    let order = load_account_order(&conn).unwrap();
    assert_eq!(order, vec!["Checking", "Savings"]);
}

// -- string set tests --

#[test]
fn test_load_hidden_categories() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO hidden_categories (category_name) VALUES ('Transfers')",
        [],
    )
    .unwrap();

    let hidden = load_hidden_categories(&conn).unwrap();
    assert_eq!(hidden, vec!["Transfers"]);
}

#[test]
fn test_load_ignored_categories() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO ignored_categories (category_name) VALUES ('Internal')",
        [],
    )
    .unwrap();

    let ignored = load_ignored_categories(&conn).unwrap();
    assert_eq!(ignored, vec!["Internal"]);
}

#[test]
fn test_load_inflow_categories() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO inflow_categories (category_name) VALUES ('Salary')",
        [],
    )
    .unwrap();

    let inflow = load_inflow_categories(&conn).unwrap();
    assert_eq!(inflow, vec!["Salary"]);
}

// -- load_budget_start_date tests --

#[test]
fn test_load_budget_start_date_none() {
    let conn = setup_test_db();
    let date = load_budget_start_date(&conn).unwrap();
    assert_eq!(date, None);
}

#[test]
fn test_load_budget_start_date_some() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO settings (key, value, text_value) VALUES ('budget_start_date', 0, '2025-01-01')",
            [],
        ).unwrap();

    let date = load_budget_start_date(&conn).unwrap();
    assert_eq!(date, Some("2025-01-01".to_string()));
}

// -- load_archived_accounts tests --

#[test]
fn test_load_archived_accounts_empty() {
    let conn = setup_test_db();
    let archived = load_archived_accounts(&conn).unwrap();
    assert!(archived.is_empty());
}

#[test]
fn test_load_archived_accounts_returns_data() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO archived_accounts (account_name) VALUES ('OldAccount')",
        [],
    )
    .unwrap();

    let archived = load_archived_accounts(&conn).unwrap();
    assert_eq!(archived, vec!["OldAccount"]);
}

// -- load_accounts tests --

#[test]
fn test_load_accounts_empty() {
    let conn = setup_test_db();
    let accounts = load_accounts(&conn).unwrap();
    assert!(accounts.is_empty());
}

#[test]
fn test_load_accounts_returns_most_recent_balance() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-01', 'Test', 'Food', -50, 1000, 'DKK', 0, 0)",
            [],
        ).unwrap();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t2', 'Checking', '2025-06-15', 'Test', 'Food', -30, 950, 'DKK', 0, 0)",
            [],
        ).unwrap();

    let accounts = load_accounts(&conn).unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].name, "Checking");
    assert_eq!(accounts[0].balance, dec!(950));
    assert_eq!(accounts[0].currency, "DKK");
}

// -- get_candidate_transactions tests --

#[test]
fn test_get_candidate_transactions_empty() {
    let conn = setup_test_db();
    let schedule = ScheduledTransaction {
        id: "sched-1".to_string(),
        description: "Netflix".to_string(),
        category: "Entertainment".to_string(),
        amount: dec!(-15.99),
        currency: "DKK".to_string(),
        recurrence: Recurrence::Monthly(15),
        next_date: "2025-02-15".to_string(),
        created_at: "2025-01-01".to_string(),
    };
    let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
    assert!(candidates.is_empty());
}

#[test]
fn test_get_candidate_transactions_by_amount() {
    let conn = setup_test_db();
    insert_tx(&conn, "t1", "Checking", "2025-02-15", -15.99);
    insert_tx(&conn, "t2", "Checking", "2025-02-15", -100.0);

    let schedule = ScheduledTransaction {
        id: "sched-1".to_string(),
        description: "Netflix".to_string(),
        category: "Entertainment".to_string(),
        amount: dec!(-15.99),
        currency: "DKK".to_string(),
        recurrence: Recurrence::Monthly(15),
        next_date: "2025-02-15".to_string(),
        created_at: "2025-01-01".to_string(),
    };
    let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].id, "t1");
}

#[test]
fn test_get_candidate_transactions_excludes_matched() {
    let conn = setup_test_db();
    insert_tx(&conn, "t1", "Checking", "2025-02-15", -15.99);
    insert_tx(&conn, "t2", "Checking", "2025-02-14", -15.99);
    conn.execute(
            "INSERT INTO schedule_matches (schedule_id, transaction_id, matched_at) VALUES ('sched-1', 't1', '2025-01-01')",
            [],
        ).unwrap();

    let schedule = ScheduledTransaction {
        id: "sched-1".to_string(),
        description: "Netflix".to_string(),
        category: "Entertainment".to_string(),
        amount: dec!(-15.99),
        currency: "DKK".to_string(),
        recurrence: Recurrence::Monthly(15),
        next_date: "2025-02-15".to_string(),
        created_at: "2025-01-01".to_string(),
    };
    let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].id, "t2");
}

#[test]
fn test_get_candidate_transactions_excludes_archived() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'ArchivedAccount', '2025-02-15', 'Payee', 'Category', -15.99, 0, 'DKK', 0, 0)",
            [],
        ).unwrap();
    conn.execute(
        "INSERT INTO archived_accounts (account_name) VALUES ('ArchivedAccount')",
        [],
    )
    .unwrap();

    let schedule = ScheduledTransaction {
        id: "sched-1".to_string(),
        description: "Netflix".to_string(),
        category: "Entertainment".to_string(),
        amount: dec!(-15.99),
        currency: "DKK".to_string(),
        recurrence: Recurrence::Monthly(15),
        next_date: "2025-02-15".to_string(),
        created_at: "2025-01-01".to_string(),
    };
    let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
    assert!(candidates.is_empty());
}

// -- load_matched_transaction_ids tests --

#[test]
fn test_load_matched_transaction_ids_empty() {
    let conn = setup_test_db();
    let matched = load_matched_transaction_ids(&conn).unwrap();
    assert!(matched.is_empty());
}

#[test]
fn test_load_matched_transaction_ids_returns_data() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO schedule_matches (schedule_id, transaction_id, matched_at) VALUES ('s1', 't1', '2025-01-01')",
            [],
        ).unwrap();
    conn.execute(
            "INSERT INTO schedule_matches (schedule_id, transaction_id, matched_at) VALUES ('s1', 't2', '2025-01-01')",
            [],
        ).unwrap();

    let matched = load_matched_transaction_ids(&conn).unwrap();
    assert_eq!(matched.len(), 2);
    assert!(matched.contains("t1"));
    assert!(matched.contains("t2"));
}

// -- load_ignored_recurring_suggestions tests --

#[test]
fn test_load_ignored_recurring_suggestions_empty() {
    let conn = setup_test_db();
    let ignored = load_ignored_recurring_suggestions(&conn).unwrap();
    assert!(ignored.is_empty());
}

#[test]
fn test_load_ignored_recurring_suggestions_returns_data() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO ignored_recurring_suggestions (suggestion_id, ignored_at) VALUES ('sg1', '2025-01-01')",
            [],
        ).unwrap();

    let ignored = load_ignored_recurring_suggestions(&conn).unwrap();
    assert_eq!(ignored.len(), 1);
    assert!(ignored.contains("sg1"));
}

// -- row_to_transaction tests --

#[test]
fn test_row_to_transaction() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-01-15', 'Grocery', 'Shopping', 'Food', -50.25, 1000.0, 'DKK', 1, 0)",
            [],
        ).unwrap();

    let mut stmt = conn.prepare(
            "SELECT id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, next_month, notes FROM transactions"
        ).unwrap();
    let tx = stmt.query_row([], row_to_transaction).unwrap();

    assert_eq!(tx.id, "t1");
    assert_eq!(tx.description, "Grocery");
    assert_eq!(tx.amount, dec!(-50.25));
    assert!(tx.cleared);
}

// -- decimal helpers tests --

#[test]
fn test_decimal_roundtrip() {
    let original = dec!(12345.67);
    let db_value = decimal_to_db(original);
    let restored = decimal_from_db(db_value);
    assert!((original - restored).abs() < dec!(0.01));
}

// -- Integration test --

#[test]
fn test_load_budget_view_data_integration() {
    let conn = setup_test_db();

    // Insert some transactions
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-15', 'Groceries', 'Food', -200, 1000, 'DKK', 1, 0)",
            [],
        ).unwrap();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month) \
             VALUES ('t2', 'Checking', '2025-06-01', 'Salary', 'Income', 5000, 5000, 'DKK', 1, 0)",
            [],
        ).unwrap();

    // Insert budget
    conn.execute(
            "INSERT INTO budget_allowances (month, category_name, amount) VALUES ('2025-06', 'Food', 500)",
            [],
        ).unwrap();

    // Insert category order
    conn.execute(
        "INSERT INTO category_order (category_name, position) VALUES ('=Essentials', 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO category_order (category_name, position) VALUES ('Food', 1)",
        [],
    )
    .unwrap();

    // Insert inflow category
    conn.execute(
        "INSERT INTO inflow_categories (category_name) VALUES ('Income')",
        [],
    )
    .unwrap();

    // We can't call load_budget_view_data directly because it needs a file path.
    // Instead test the internal pieces together.
    let archived = load_archived_accounts(&conn).unwrap();
    let txs = load_transactions(&conn, &archived).unwrap();
    let all_budgets = load_all_budgets(&conn).unwrap();
    let schedules = load_scheduled_transactions(&conn).unwrap();
    let targets = load_category_targets(&conn).unwrap();
    let inflow = load_inflow_categories(&conn).unwrap();
    let budget_start = load_budget_start_date(&conn).unwrap();

    let result = calculate_budget_for_month(
        txs.clone(),
        archived,
        all_budgets,
        schedules,
        targets,
        inflow,
        budget_start,
        "2025-06".to_string(),
        "2025-06".to_string(),
    );

    let food = result
        .category_sums
        .iter()
        .find(|s| s.category == "Food")
        .expect("Food category should exist");
    assert_eq!(food.outflow, dec!(200));
    assert_eq!(food.budget, Some(dec!(500)));
    assert!(food.all_cleared);

    let income = result
        .category_sums
        .iter()
        .find(|s| s.category == "Income")
        .expect("Income category should exist");
    assert_eq!(income.inflow, dec!(5000));

    // Verify other data was loaded
    let order = load_category_order(&conn).unwrap();
    assert_eq!(order, vec!["=Essentials", "Food"]);
}

// -- save_budget / delete_budget tests --

#[test]
fn test_save_budget() {
    let conn = setup_test_db();
    save_budget(&conn, "Food", "2025-06", dec!(500)).unwrap();

    let budgets = load_all_budgets(&conn).unwrap();
    assert_eq!(budgets["2025-06"]["Food"], dec!(500));
}

#[test]
fn test_save_budget_overwrites() {
    let conn = setup_test_db();
    save_budget(&conn, "Food", "2025-06", dec!(500)).unwrap();
    save_budget(&conn, "Food", "2025-06", dec!(600)).unwrap();

    let budgets = load_all_budgets(&conn).unwrap();
    assert_eq!(budgets["2025-06"]["Food"], dec!(600));
}

#[test]
fn test_delete_budget() {
    let conn = setup_test_db();
    save_budget(&conn, "Food", "2025-06", dec!(500)).unwrap();
    delete_budget(&conn, "Food", "2025-06").unwrap();

    let budgets = load_all_budgets(&conn).unwrap();
    assert!(
        budgets.is_empty()
            || !budgets.contains_key("2025-06")
            || !budgets["2025-06"].contains_key("Food")
    );
}
