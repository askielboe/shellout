use super::*;
use crate::calculate_budget_for_month;
use rust_decimal_macros::dec;

fn setup_test_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    // Use the production schema (`init_db`) rather than a hand-maintained
    // copy. A bespoke test schema silently drifts from production — e.g. it
    // used to omit the `reconciled` column — so tests could pass against a
    // shape the app never runs. Building on `init_db` keeps them in lockstep.
    init_db(&conn).unwrap();
    conn
}

fn insert_tx(conn: &Connection, id: &str, account: &str, date: &str, amount: f64) {
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, currency, cleared, next_month) \
             VALUES (?1, ?2, ?3, 'Test', 'Food', ?4, 'DKK', 0, 0)",
            rusqlite::params![id, account, date, amount],
        )
        .unwrap();
}

fn schedule(id: &str, next_date: &str, recurrence: Recurrence) -> ScheduledTransaction {
    ScheduledTransaction {
        id: id.to_string(),
        description: "Netflix".to_string(),
        category: "Entertainment".to_string(),
        amount: dec!(-15.99),
        currency: "DKK".to_string(),
        recurrence,
        next_date: next_date.to_string(),
        created_at: "2025-01-01".to_string(),
    }
}

fn target(id: &str, date: &str, amount: Decimal) -> CategoryTarget {
    CategoryTarget {
        id: id.to_string(),
        category_name: id.to_string(),
        target_amount: amount,
        target_date: date.to_string(),
        saved_amount: Decimal::ZERO,
        created_at: "2025-01-01".to_string(),
        recurrence: None,
    }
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
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-15', 'Grocery', 'Shopping', 'Food', -50.25, 'DKK', 1, 0)",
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
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-01', 'Test', 'Food', 'Groceries', -50, 'DKK', 0, 0)",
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
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-01', 'Netto', 'Food', -50, 'DKK', 0, 0)",
            [],
        ).unwrap();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, currency, cleared, next_month) \
             VALUES ('t2', 'Checking', '2025-06-02', 'Aldi', 'Food', -30, 'DKK', 0, 0)",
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
fn test_load_accounts_returns_balance_from_account_balances() {
    let conn = setup_test_db();
    // Accounts are listed from transactions; their balance/currency come from
    // the account_balances table (populated from the bank source).
    insert_tx(&conn, "t1", "Checking", "2025-06-01", -50.0);
    insert_tx(&conn, "t2", "Checking", "2025-06-15", -30.0);
    conn.execute(
        "INSERT INTO account_balances (account_name, balance, currency) VALUES ('Checking', 950, 'EUR')",
        [],
    )
    .unwrap();

    let accounts = load_accounts(&conn).unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].name, "Checking");
    assert_eq!(accounts[0].balance, dec!(950));
    assert_eq!(accounts[0].currency, "EUR");
}

#[test]
fn test_load_accounts_defaults_balance_to_zero_without_balance_row() {
    let conn = setup_test_db();
    insert_tx(&conn, "t1", "Checking", "2025-06-01", -50.0);

    let accounts = load_accounts(&conn).unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].name, "Checking");
    assert_eq!(accounts[0].balance, dec!(0));
    assert_eq!(accounts[0].currency, "DKK");
}

// -- get_candidate_transactions tests --

#[test]
fn test_get_candidate_transactions_empty() {
    let conn = setup_test_db();
    let schedule = schedule("sched-1", "2025-02-15", Recurrence::Monthly(15));
    let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
    assert!(candidates.is_empty());
}

#[test]
fn test_get_candidate_transactions_by_amount() {
    let conn = setup_test_db();
    insert_tx(&conn, "t1", "Checking", "2025-02-15", -15.99);
    insert_tx(&conn, "t2", "Checking", "2025-02-15", -100.0);

    let schedule = schedule("sched-1", "2025-02-15", Recurrence::Monthly(15));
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

    let schedule = schedule("sched-1", "2025-02-15", Recurrence::Monthly(15));
    let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].id, "t2");
}

#[test]
fn test_get_candidate_transactions_excludes_archived() {
    let conn = setup_test_db();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, currency, cleared, next_month) \
             VALUES ('t1', 'ArchivedAccount', '2025-02-15', 'Payee', 'Category', -15.99, 'DKK', 0, 0)",
            [],
        ).unwrap();
    conn.execute(
        "INSERT INTO archived_accounts (account_name) VALUES ('ArchivedAccount')",
        [],
    )
    .unwrap();

    let schedule = schedule("sched-1", "2025-02-15", Recurrence::Monthly(15));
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
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-01-15', 'Grocery', 'Shopping', 'Food', -50.25, 'DKK', 1, 0)",
            [],
        ).unwrap();

    let mut stmt = conn.prepare(
            "SELECT id, account_name, date, description, category_name, user_category, amount, currency, cleared, next_month, notes FROM transactions"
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
fn test_budget_view_load_pipeline_integration() {
    let conn = setup_test_db();

    // Insert some transactions
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, currency, cleared, next_month) \
             VALUES ('t1', 'Checking', '2025-06-15', 'Groceries', 'Food', -200, 'DKK', 1, 0)",
            [],
        ).unwrap();
    conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, currency, cleared, next_month) \
             VALUES ('t2', 'Checking', '2025-06-01', 'Salary', 'Income', 5000, 'DKK', 1, 0)",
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

    // Exercise the full read pipeline the budget view relies on: load each
    // input from the DB, then fold them through calculate_budget_for_month.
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

// ============================================================================
// import_transactions — characterization tests.
//
// These pin the dedup contract:
//   - new IDs land as new rows,
//   - duplicate IDs are skipped without modifying the existing row
//     (so user edits like `cleared` / `user_category` / `notes` survive),
//   - records with no JSON `Id` get a deterministic `gen_<hex>` ID
//     and the second-time-the-same-record-is-imported path skips them.
//
// Behaviour previously only tested via the HTTP layer in
// `shellout-server/tests/api_tests.rs::import_*`. Lifting it here means
// the coverage survives the server's removal in Phase 4.
// ============================================================================

mod import_tests {
    use super::*;

    /// Columns read by [`read_full_tx`]: account_name, date, description,
    /// category_name, currency, amount, currency, cleared, next_month,
    /// user_category, notes.
    type FullTxRow = (
        String,
        String,
        String,
        String,
        String,
        f64,
        String,
        i32,
        i32,
        Option<String>,
        Option<String>,
    );

    /// Reads a single row's textual columns for cross-check assertions.
    fn read_full_tx(conn: &Connection, id: &str) -> FullTxRow {
        conn.query_row(
            "SELECT account_name, date, description, category_name, currency,
                    amount, currency, cleared, next_month, user_category, notes
             FROM transactions WHERE id = ?1",
            rusqlite::params![id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, f64>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i32>(7)?,
                    row.get::<_, i32>(8)?,
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, Option<String>>(10)?,
                ))
            },
        )
        .unwrap()
    }

    fn count_rows(conn: &Connection) -> usize {
        conn.query_row("SELECT COUNT(*) FROM transactions", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap() as usize
    }

    fn one_record(id_field: &str, date: &str, amount: f64) -> String {
        format!(
            r#"[{{
                "Id": "{id_field}",
                "AccountName": "Bank",
                "Date": "{date}",
                "Description": "Test",
                "CategoryName": "Food",
                "Amount": {amount},
                "Balance": 1000.0,
                "Currency": "DKK"
            }}]"#
        )
    }

    #[test]
    fn import_single_record_returns_one_imported_zero_skipped() {
        let conn = setup_test_db();
        let json = one_record("tx1", "2025-01-01", -10.0);

        let (imported, skipped) = import_transactions(&conn, &json).unwrap();

        assert_eq!(imported, 1);
        assert_eq!(skipped, 0);
        assert_eq!(count_rows(&conn), 1);
    }

    #[test]
    fn import_writes_every_provided_column() {
        let conn = setup_test_db();
        let json = r#"[{
            "Id": "tx-full",
            "AccountName": "Checking",
            "Date": "2025-06-15",
            "Description": "Grocery Store",
            "CategoryName": "Groceries",
            "Amount": -123.45,
            "Currency": "USD"
        }]"#;

        import_transactions(&conn, json).unwrap();

        let (acct, date, desc, cat, _, amt, ccy, cleared, next, ucat, notes) =
            read_full_tx(&conn, "tx-full");
        assert_eq!(acct, "Checking");
        assert_eq!(date, "2025-06-15");
        assert_eq!(desc, "Grocery Store");
        assert_eq!(cat, "Groceries");
        assert_eq!(ccy, "USD");
        assert!((amt - -123.45).abs() < 1e-9);
        // Schema defaults: cleared / next_month are 0; user_category and
        // notes are NULL. The importer doesn't touch any of these.
        assert_eq!(cleared, 0);
        assert_eq!(next, 0);
        assert!(ucat.is_none());
        assert!(notes.is_none());
    }

    #[test]
    fn import_duplicate_id_returns_skipped_count_and_does_not_touch_row() {
        let conn = setup_test_db();
        let first = one_record("dup1", "2025-01-01", -10.0);

        let (imp1, skip1) = import_transactions(&conn, &first).unwrap();
        assert_eq!((imp1, skip1), (1, 0));

        // Simulate a user edit on the inserted row before the second import.
        conn.execute(
            "UPDATE transactions SET cleared = 1, user_category = 'Coffee',
             next_month = 1, notes = 'manual note' WHERE id = 'dup1'",
            [],
        )
        .unwrap();

        // Re-import the same record (this is what a re-sync does on overlapping fetches).
        // The user's edits must survive.
        let second = one_record("dup1", "2025-01-01", -10.0);
        let (imp2, skip2) = import_transactions(&conn, &second).unwrap();

        assert_eq!(imp2, 0);
        assert_eq!(skip2, 1);
        assert_eq!(count_rows(&conn), 1);
        let (_, _, _, _, _, _, _, cleared, next, ucat, notes) = read_full_tx(&conn, "dup1");
        assert_eq!(cleared, 1, "user's cleared flag must survive re-import");
        assert_eq!(next, 1, "user's next_month flag must survive re-import");
        assert_eq!(
            ucat.as_deref(),
            Some("Coffee"),
            "user_category must survive re-import"
        );
        assert_eq!(
            notes.as_deref(),
            Some("manual note"),
            "notes must survive re-import"
        );
    }

    #[test]
    fn import_empty_array_returns_zero_counts() {
        let conn = setup_test_db();
        let (imp, skip) = import_transactions(&conn, "[]").unwrap();
        assert_eq!(imp, 0);
        assert_eq!(skip, 0);
        assert_eq!(count_rows(&conn), 0);
    }

    #[test]
    fn import_invalid_json_returns_query_failed_with_parse_message() {
        let conn = setup_test_db();
        let err = import_transactions(&conn, "not valid json").unwrap_err();
        match err {
            DbError::QueryFailed { message } => {
                assert!(
                    message.contains("Failed to parse JSON"),
                    "expected 'Failed to parse JSON' in error message, got: {message}"
                );
            }
            other => panic!("expected QueryFailed, got {other:?}"),
        }
        assert_eq!(
            count_rows(&conn),
            0,
            "no rows should be written on parse failure"
        );
    }

    #[test]
    fn import_overlapping_batch_classifies_records_correctly() {
        // Three records imported; then a second batch with one repeat and
        // two new. The counts must reflect (new=2, skipped=1).
        let conn = setup_test_db();
        let batch1 = format!(
            "[{}, {}, {}]",
            one_record("a", "2025-01-01", -1.0)
                .trim_start_matches('[')
                .trim_end_matches(']'),
            one_record("b", "2025-01-02", -2.0)
                .trim_start_matches('[')
                .trim_end_matches(']'),
            one_record("c", "2025-01-03", -3.0)
                .trim_start_matches('[')
                .trim_end_matches(']'),
        );
        import_transactions(&conn, &batch1).unwrap();

        let batch2 = format!(
            "[{}, {}, {}]",
            one_record("b", "2025-01-02", -2.0)
                .trim_start_matches('[')
                .trim_end_matches(']'),
            one_record("d", "2025-01-04", -4.0)
                .trim_start_matches('[')
                .trim_end_matches(']'),
            one_record("e", "2025-01-05", -5.0)
                .trim_start_matches('[')
                .trim_end_matches(']'),
        );
        let (imp, skip) = import_transactions(&conn, &batch2).unwrap();

        assert_eq!(imp, 2, "d and e are new");
        assert_eq!(skip, 1, "b already exists");
        assert_eq!(count_rows(&conn), 5);
    }

    #[test]
    fn import_record_with_missing_id_gets_synthesised_gen_prefix() {
        let conn = setup_test_db();
        let json = r#"[{
            "Date": "2025-03-01",
            "Amount": -50.0,
            "Balance": 200.0
        }]"#;
        import_transactions(&conn, json).unwrap();

        let id: String = conn
            .query_row("SELECT id FROM transactions LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert!(
            id.starts_with("gen_"),
            "missing-Id record should get a 'gen_' prefixed ID, got: {id}"
        );
    }

    #[test]
    fn import_missing_id_path_is_idempotent_across_runs() {
        // Two imports of the same Id-less record must hash to the same
        // synthesised ID, so the second run skips it under INSERT OR IGNORE.
        let conn = setup_test_db();
        let json = r#"[{
            "Date": "2025-03-01",
            "AccountName": "Bank",
            "Description": "Test",
            "Amount": -50.0,
            "Balance": 200.0,
            "Currency": "DKK"
        }]"#;

        let (imp1, skip1) = import_transactions(&conn, json).unwrap();
        assert_eq!((imp1, skip1), (1, 0));

        let (imp2, skip2) = import_transactions(&conn, json).unwrap();
        assert_eq!(
            imp2, 0,
            "second import of same Id-less record must not duplicate"
        );
        assert_eq!(skip2, 1);
        assert_eq!(count_rows(&conn), 1);
    }

    #[test]
    fn import_applies_defaults_for_missing_optional_fields() {
        let conn = setup_test_db();
        let json = r#"[{
            "Date": "2025-03-01",
            "Amount": -50.0,
            "Balance": 200.0
        }]"#;
        import_transactions(&conn, json).unwrap();

        let id: String = conn
            .query_row("SELECT id FROM transactions LIMIT 1", [], |r| r.get(0))
            .unwrap();
        let (acct, _, desc, cat, _, _, ccy, _, _, _, _) = read_full_tx(&conn, &id);
        assert_eq!(acct, "");
        assert_eq!(desc, "");
        assert_eq!(cat, "");
        assert_eq!(ccy, "DKK", "missing currency defaults to DKK");
    }

    #[test]
    fn import_many_records_returns_correct_total() {
        let conn = setup_test_db();
        let records: Vec<String> = (0..100)
            .map(|i| {
                format!(
                    r#"{{"Id":"tx{i}","AccountName":"Bank","Date":"2025-01-01","Description":"Test {i}","CategoryName":"Misc","Amount":{},"Balance":0.0,"Currency":"DKK"}}"#,
                    -(i as f64)
                )
            })
            .collect();
        let json = format!("[{}]", records.join(","));

        let (imp, skip) = import_transactions(&conn, &json).unwrap();
        assert_eq!(imp, 100);
        assert_eq!(skip, 0);
        assert_eq!(count_rows(&conn), 100);
    }

    #[test]
    fn import_partial_batch_with_mix_of_explicit_and_synthesised_ids() {
        // Real-world exports can mix records that have IDs with ones
        // that don't (e.g. older imports from a previous tool). Both paths
        // must work in the same array.
        let conn = setup_test_db();
        let json = r#"[
            {"Id": "explicit-1", "Date": "2025-01-01", "Amount": -1.0, "Balance": 0.0},
            {"Date": "2025-01-02", "Amount": -2.0, "Balance": 0.0},
            {"Id": "explicit-2", "Date": "2025-01-03", "Amount": -3.0, "Balance": 0.0}
        ]"#;
        let (imp, skip) = import_transactions(&conn, json).unwrap();

        assert_eq!(imp, 3);
        assert_eq!(skip, 0);
        let ids: Vec<String> = conn
            .prepare("SELECT id FROM transactions ORDER BY date")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(ids[0], "explicit-1");
        assert!(ids[1].starts_with("gen_"));
        assert_eq!(ids[2], "explicit-2");
    }

    #[test]
    fn import_preserves_currency_as_provided() {
        let conn = setup_test_db();
        let json = r#"[{
            "Id": "ccy1",
            "Date": "2025-01-01",
            "Amount": -10.0,
            "Balance": 100.0,
            "Currency": "EUR"
        }]"#;
        import_transactions(&conn, json).unwrap();

        let (_, _, _, _, _, _, ccy, _, _, _, _) = read_full_tx(&conn, "ccy1");
        assert_eq!(ccy, "EUR");
    }
}

// ============================================================================
// Notes sanitisation — pure-function characterization.
// `sanitize_notes` survives in shellout-core untouched; pin its shape
// (control-char filter except '\n', trim, 500-char truncation, empty→None).
// ============================================================================

#[test]
fn sanitize_notes_returns_none_for_empty_string() {
    assert!(sanitize_notes("").is_none());
}

#[test]
fn sanitize_notes_returns_none_for_whitespace_only() {
    assert!(sanitize_notes("   \t  ").is_none());
}

#[test]
fn sanitize_notes_returns_none_after_stripping_control_chars() {
    // \0, \x07 etc are control chars and get filtered; result is empty → None.
    assert!(sanitize_notes("\0\x07").is_none());
}

#[test]
fn sanitize_notes_preserves_newlines() {
    let cleaned = sanitize_notes("line1\nline2").unwrap();
    assert_eq!(cleaned, "line1\nline2");
}

#[test]
fn sanitize_notes_strips_control_chars_except_newline() {
    let cleaned = sanitize_notes("a\0b\x07c\nd").unwrap();
    assert_eq!(cleaned, "abc\nd");
}

#[test]
fn sanitize_notes_trims_surrounding_whitespace() {
    let cleaned = sanitize_notes("  hello  ").unwrap();
    assert_eq!(cleaned, "hello");
}

#[test]
fn sanitize_notes_truncates_to_500_chars() {
    let long = "x".repeat(600);
    let cleaned = sanitize_notes(&long).unwrap();
    assert_eq!(cleaned.chars().count(), 500);
}

#[test]
fn sanitize_notes_truncation_counts_chars_not_bytes() {
    // 600 multi-byte chars should still truncate to 500 chars (not bytes).
    let long = "é".repeat(600);
    let cleaned = sanitize_notes(&long).unwrap();
    assert_eq!(cleaned.chars().count(), 500);
}

// ============================================================================
// Cross-table rename — `rename_category` updates seven different tables.
// This is the highest-risk write; pin it explicitly.
// ============================================================================

#[test]
fn rename_category_renames_user_category_on_transactions_and_returns_ids() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO transactions (id, account_name, date, description, category_name, \
         user_category, amount, currency, cleared, next_month) \
         VALUES ('t1','Bank','2025-01-01','x','imp','OldCat',-1.0,'DKK',0,0), \
                ('t2','Bank','2025-01-02','y','imp','OldCat',-2.0,'DKK',0,0), \
                ('t3','Bank','2025-01-03','z','imp','Other',-3.0,'DKK',0,0)",
        [],
    )
    .unwrap();

    let affected = rename_category(&conn, "OldCat", "NewCat").unwrap();
    let mut sorted = affected.clone();
    sorted.sort();
    assert_eq!(sorted, vec!["t1".to_string(), "t2".to_string()]);

    let cats: Vec<String> = conn
        .prepare("SELECT user_category FROM transactions ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get::<_, Option<String>>(0))
        .unwrap()
        .map(|r| r.unwrap().unwrap_or_default())
        .collect();
    assert_eq!(cats, vec!["NewCat", "NewCat", "Other"]);
}

#[test]
fn rename_category_propagates_to_budget_allowances_and_set_tables() {
    let conn = setup_test_db();
    save_budget(&conn, "OldCat", "2025-01", dec!(500)).unwrap();
    hide_category(&conn, "OldCat").unwrap();
    ignore_category(&conn, "OldCat").unwrap();
    add_inflow_category(&conn, "OldCat").unwrap();
    save_category_order(&conn, &["OldCat".into(), "Other".into()]).unwrap();

    rename_category(&conn, "OldCat", "NewCat").unwrap();

    let budgets = load_all_budgets(&conn).unwrap();
    assert!(budgets["2025-01"].contains_key("NewCat"));
    assert!(!budgets["2025-01"].contains_key("OldCat"));
    assert_eq!(load_hidden_categories(&conn).unwrap(), vec!["NewCat"]);
    assert_eq!(load_ignored_categories(&conn).unwrap(), vec!["NewCat"]);
    assert_eq!(load_inflow_categories(&conn).unwrap(), vec!["NewCat"]);
    let order = load_category_order(&conn).unwrap();
    assert_eq!(order, vec!["NewCat".to_string(), "Other".to_string()]);
}

#[test]
fn rename_category_updates_scheduled_transactions() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO scheduled_transactions (id, description, category, amount, currency, \
         recurrence, next_date, created_at) VALUES \
         ('s1','rent','OldCat',-1000.0,'DKK','monthly','2025-02-01','2025-01-01 00:00:00')",
        [],
    )
    .unwrap();

    rename_category(&conn, "OldCat", "NewCat").unwrap();

    let cat: String = conn
        .query_row(
            "SELECT category FROM scheduled_transactions WHERE id='s1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cat, "NewCat");
}

#[test]
fn rename_category_remaps_category_target_id_and_name() {
    // category_targets.id is "target-<category>"; rename must rewrite both
    // the id AND the category_name column.
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO category_targets (id, category_name, target_amount, target_date, \
         saved_amount, created_at) VALUES \
         ('target-OldCat','OldCat',1000.0,'2025-12','0.0','2025-01-01')",
        [],
    )
    .unwrap();

    rename_category(&conn, "OldCat", "NewCat").unwrap();

    let (id, name): (String, String) = conn
        .query_row(
            "SELECT id, category_name FROM category_targets LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(id, "target-NewCat");
    assert_eq!(name, "NewCat");
}

// ============================================================================
// Payee rename + category unassign/reassign — affected-ID return contracts.
// These are the basis for the TUI's undo machinery (it stores the IDs to
// know what to revert), so the return value matters.
// ============================================================================

#[test]
fn rename_payee_returns_affected_ids_and_updates_descriptions() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO transactions (id, account_name, date, description, category_name, \
         amount, currency, cleared, next_month) VALUES \
         ('p1','Bank','2025-01-01','OldPayee','c',-1.0,'DKK',0,0), \
         ('p2','Bank','2025-01-02','OldPayee','c',-2.0,'DKK',0,0), \
         ('p3','Bank','2025-01-03','Other','c',-3.0,'DKK',0,0)",
        [],
    )
    .unwrap();

    let mut affected = rename_payee(&conn, "OldPayee", "NewPayee").unwrap();
    affected.sort();
    assert_eq!(affected, vec!["p1".to_string(), "p2".to_string()]);

    let descs: Vec<String> = conn
        .prepare("SELECT description FROM transactions ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(descs, vec!["NewPayee", "NewPayee", "Other"]);
}

#[test]
fn unassign_category_returns_ids_and_nulls_user_category() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO transactions (id, account_name, date, description, category_name, \
         user_category, amount, currency, cleared, next_month) VALUES \
         ('u1','Bank','2025-01-01','x','imp','Cat',-1.0,'DKK',0,0), \
         ('u2','Bank','2025-01-02','y','imp','Cat',-2.0,'DKK',0,0), \
         ('u3','Bank','2025-01-03','z','imp','Other',-3.0,'DKK',0,0)",
        [],
    )
    .unwrap();

    let mut affected = unassign_category(&conn, "Cat").unwrap();
    affected.sort();
    assert_eq!(affected, vec!["u1".to_string(), "u2".to_string()]);

    let nulls: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM transactions WHERE user_category IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(nulls, 2);
}

#[test]
fn reassign_category_moves_rows_and_returns_affected() {
    let conn = setup_test_db();
    conn.execute(
        "INSERT INTO transactions (id, account_name, date, description, category_name, \
         user_category, amount, currency, cleared, next_month) VALUES \
         ('r1','Bank','2025-01-01','x','imp','From',-1.0,'DKK',0,0), \
         ('r2','Bank','2025-01-02','y','imp','From',-2.0,'DKK',0,0)",
        [],
    )
    .unwrap();

    let mut affected = reassign_category(&conn, "From", "To").unwrap();
    affected.sort();
    assert_eq!(affected, vec!["r1".to_string(), "r2".to_string()]);

    let cats: Vec<String> = conn
        .prepare("SELECT user_category FROM transactions ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get::<_, Option<String>>(0))
        .unwrap()
        .map(|r| r.unwrap().unwrap())
        .collect();
    assert_eq!(cats, vec!["To", "To"]);
}

// ============================================================================
// Bulk write paths. These take Vec<&str> of IDs and run a single SQL
// statement with IN(?...) placeholders. Pin the happy path + empty input.
// ============================================================================

#[test]
fn update_user_category_bulk_updates_only_targeted_ids() {
    let conn = setup_test_db();
    insert_tx(&conn, "a", "Bank", "2025-01-01", -1.0);
    insert_tx(&conn, "b", "Bank", "2025-01-02", -2.0);
    insert_tx(&conn, "c", "Bank", "2025-01-03", -3.0);

    update_user_category_bulk(&conn, &["a", "c"], "Food").unwrap();

    let cats: Vec<Option<String>> = conn
        .prepare("SELECT user_category FROM transactions ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(cats[0].as_deref(), Some("Food"));
    assert!(cats[1].is_none());
    assert_eq!(cats[2].as_deref(), Some("Food"));
}

#[test]
fn update_user_category_bulk_no_op_on_empty_ids() {
    let conn = setup_test_db();
    insert_tx(&conn, "a", "Bank", "2025-01-01", -1.0);
    update_user_category_bulk(&conn, &[], "Food").unwrap();
    let cat: Option<String> = conn
        .query_row(
            "SELECT user_category FROM transactions WHERE id='a'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(cat.is_none());
}

#[test]
fn set_transactions_cleared_bulk_flips_only_targeted_ids() {
    let conn = setup_test_db();
    insert_tx(&conn, "a", "Bank", "2025-01-01", -1.0);
    insert_tx(&conn, "b", "Bank", "2025-01-02", -2.0);

    set_transactions_cleared_bulk(&conn, &["a"], true).unwrap();
    let flags: Vec<i32> = conn
        .prepare("SELECT cleared FROM transactions ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(flags, vec![1, 0]);
}

#[test]
fn set_transactions_next_month_bulk_flips_only_targeted_ids() {
    let conn = setup_test_db();
    insert_tx(&conn, "a", "Bank", "2025-01-01", -1.0);
    insert_tx(&conn, "b", "Bank", "2025-01-02", -2.0);

    set_transactions_next_month_bulk(&conn, &["b"], true).unwrap();
    let flags: Vec<i32> = conn
        .prepare("SELECT next_month FROM transactions ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(flags, vec![0, 1]);
}

// ============================================================================
// `save_order` is the atomic-replacement primitive (DELETE FROM + bulk
// INSERT). Cover the replace-not-merge semantics explicitly.
// ============================================================================

#[test]
fn save_category_order_replaces_existing_order_entirely() {
    let conn = setup_test_db();
    save_category_order(&conn, &["A".into(), "B".into(), "C".into()]).unwrap();
    save_category_order(&conn, &["B".into(), "A".into()]).unwrap();

    // The second call must have wiped C, not merged with the first.
    let order = load_category_order(&conn).unwrap();
    assert_eq!(order, vec!["B".to_string(), "A".to_string()]);
}

#[test]
fn save_account_order_replaces_existing_order_entirely() {
    let conn = setup_test_db();
    save_account_order(&conn, &["Bank".into(), "Savings".into()]).unwrap();
    save_account_order(&conn, &["Savings".into()]).unwrap();

    let order = load_account_order(&conn).unwrap();
    assert_eq!(order, vec!["Savings".to_string()]);
}

// ============================================================================
// Single-field writes — happy-path smoke for the simpler functions so the
// remaining writes.rs surface has at least one direct caller each. Each
// asserts the SQL ran and the row landed; edge cases (multi-row, missing
// id) are left for opportunistic coverage later.
// ============================================================================

#[test]
fn set_transaction_notes_writes_sanitised_value() {
    let conn = setup_test_db();
    insert_tx(&conn, "a", "Bank", "2025-01-01", -1.0);
    set_transaction_notes(&conn, "a", Some("  hello\0world  ")).unwrap();
    let note: Option<String> = conn
        .query_row("SELECT notes FROM transactions WHERE id='a'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(note.as_deref(), Some("helloworld"));
}

#[test]
fn set_transaction_notes_with_none_clears_existing() {
    let conn = setup_test_db();
    insert_tx(&conn, "a", "Bank", "2025-01-01", -1.0);
    set_transaction_notes(&conn, "a", Some("first")).unwrap();
    set_transaction_notes(&conn, "a", None).unwrap();
    let note: Option<String> = conn
        .query_row("SELECT notes FROM transactions WHERE id='a'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(note.is_none());
}

#[test]
fn set_transaction_cleared_toggles_single_row() {
    let conn = setup_test_db();
    insert_tx(&conn, "a", "Bank", "2025-01-01", -1.0);
    set_transaction_cleared(&conn, "a", true).unwrap();
    let v: i32 = conn
        .query_row("SELECT cleared FROM transactions WHERE id='a'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(v, 1);
    set_transaction_cleared(&conn, "a", false).unwrap();
    let v: i32 = conn
        .query_row("SELECT cleared FROM transactions WHERE id='a'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(v, 0);
}

#[test]
fn archive_account_is_idempotent() {
    let conn = setup_test_db();
    archive_account(&conn, "Bank").unwrap();
    archive_account(&conn, "Bank").unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM archived_accounts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
}

#[test]
fn unarchive_account_removes_existing_and_is_idempotent_when_absent() {
    let conn = setup_test_db();
    archive_account(&conn, "Bank").unwrap();
    unarchive_account(&conn, "Bank").unwrap();
    unarchive_account(&conn, "Bank").unwrap(); // no-op on absent
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM archived_accounts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn save_budget_start_date_persists_and_clears() {
    let conn = setup_test_db();
    save_budget_start_date(&conn, Some("2025-01-01")).unwrap();
    assert_eq!(
        load_budget_start_date(&conn).unwrap().as_deref(),
        Some("2025-01-01")
    );
    save_budget_start_date(&conn, None).unwrap();
    assert!(load_budget_start_date(&conn).unwrap().is_none());
}

#[test]
fn save_budget_start_date_empty_string_clears() {
    let conn = setup_test_db();
    save_budget_start_date(&conn, Some("2025-01-01")).unwrap();
    save_budget_start_date(&conn, Some("")).unwrap();
    assert!(load_budget_start_date(&conn).unwrap().is_none());
}

#[test]
fn bulk_flags_accept_empty_ids_and_can_be_unset() {
    let conn = setup_test_db();
    insert_tx(&conn, "a", "Bank", "2025-01-01", -1.0);

    set_transactions_cleared_bulk(&conn, &[], true).unwrap();
    set_transactions_next_month_bulk(&conn, &[], true).unwrap();
    set_transactions_next_month_bulk(&conn, &["a"], true).unwrap();
    set_transactions_next_month_bulk(&conn, &["a"], false).unwrap();

    let flags: (i32, i32) = conn
        .query_row(
            "SELECT cleared, next_month FROM transactions WHERE id = 'a'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(flags, (0, 0));
}

#[test]
fn category_changes_return_empty_for_missing_categories() {
    let conn = setup_test_db();
    insert_tx(&conn, "a", "Bank", "2025-01-01", -1.0);

    assert!(unassign_category(&conn, "Missing").unwrap().is_empty());
    assert!(
        reassign_category(&conn, "Missing", "Other")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn load_accounts_groups_same_day_transactions_by_account() {
    let conn = setup_test_db();
    insert_tx(&conn, "a", "Checking", "2025-01-15", -10.0);
    insert_tx(&conn, "b", "Checking", "2025-01-15", -20.0);
    insert_tx(&conn, "c", "Savings", "2025-01-10", 30.0);
    conn.execute(
        "INSERT INTO account_balances (account_name, balance, currency) VALUES
         ('Checking', 500, 'DKK'), ('Savings', 2000, 'EUR')",
        [],
    )
    .unwrap();

    let accounts = load_accounts(&conn).unwrap();
    assert_eq!(accounts.len(), 2);
    assert_eq!(accounts[0].name, "Checking");
    assert_eq!(accounts[0].balance, dec!(500));
    assert_eq!(accounts[1].name, "Savings");
    assert_eq!(accounts[1].currency, "EUR");
}

#[test]
fn budget_sets_and_multiple_months_round_trip() {
    let conn = setup_test_db();
    save_budget(&conn, "Food", "2025-01", dec!(500)).unwrap();
    save_budget(&conn, "Transport", "2025-01", dec!(200)).unwrap();
    save_budget(&conn, "Food", "2025-02", dec!(550)).unwrap();
    delete_budget(&conn, "Missing", "2025-01").unwrap();

    let budgets = load_all_budgets(&conn).unwrap();
    assert_eq!(budgets.len(), 2);
    assert_eq!(budgets["2025-01"]["Transport"], dec!(200));
    assert_eq!(budgets["2025-02"]["Food"], dec!(550));

    hide_category(&conn, "Food").unwrap();
    hide_category(&conn, "Food").unwrap();
    unhide_category(&conn, "Food").unwrap();
    ignore_category(&conn, "Food").unwrap();
    unignore_category(&conn, "Food").unwrap();
    add_inflow_category(&conn, "Income").unwrap();
    remove_inflow_category(&conn, "Income").unwrap();

    assert!(load_hidden_categories(&conn).unwrap().is_empty());
    assert!(load_ignored_categories(&conn).unwrap().is_empty());
    assert!(load_inflow_categories(&conn).unwrap().is_empty());
}

#[test]
fn category_targets_replace_delete_and_sort() {
    let conn = setup_test_db();
    let mut later = target("Later", "2025-12", dec!(1000));
    let sooner = target("Sooner", "2025-06", dec!(500));
    save_category_target(&conn, &later).unwrap();
    save_category_target(&conn, &sooner).unwrap();

    later.target_amount = dec!(1200);
    later.saved_amount = dec!(200);
    later.recurrence = Some(Recurrence::Yearly);
    save_category_target(&conn, &later).unwrap();

    let targets = load_category_targets(&conn).unwrap();
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0].id, "Sooner");
    assert_eq!(targets[1].target_amount, dec!(1200));
    assert_eq!(targets[1].saved_amount, dec!(200));
    assert_eq!(targets[1].recurrence, Some(Recurrence::Yearly));

    delete_category_target(&conn, "Missing").unwrap();
    delete_category_target(&conn, "Sooner").unwrap();
    assert_eq!(load_category_targets(&conn).unwrap().len(), 1);
}

#[test]
fn schedules_round_trip_every_recurrence() {
    let conn = setup_test_db();
    let recurrences = [
        Recurrence::Once,
        Recurrence::Weekly,
        Recurrence::Biweekly,
        Recurrence::MonthlyLast,
        Recurrence::Bimonthly,
        Recurrence::Quarterly,
        Recurrence::Semiannual,
        Recurrence::Yearly,
    ];

    for (index, recurrence) in recurrences.iter().copied().enumerate() {
        save_scheduled_transaction(
            &conn,
            &schedule(
                &format!("schedule-{index}"),
                &format!("2025-{:02}-01", index + 1),
                recurrence,
            ),
        )
        .unwrap();
    }

    let schedules = load_scheduled_transactions(&conn).unwrap();
    assert_eq!(schedules.len(), recurrences.len());
    for (schedule, recurrence) in schedules.iter().zip(recurrences) {
        assert_eq!(schedule.recurrence, recurrence);
    }
}

#[test]
fn schedule_updates_and_idempotent_sets_round_trip() {
    let conn = setup_test_db();
    let first = schedule("first", "2025-06-01", Recurrence::Monthly(1));
    let second = schedule("second", "2025-03-01", Recurrence::Monthly(1));
    save_scheduled_transaction(&conn, &first).unwrap();
    save_scheduled_transaction(&conn, &second).unwrap();

    let mut replacement = first.clone();
    replacement.description = "Premium".to_string();
    replacement.amount = dec!(-22.99);
    save_scheduled_transaction(&conn, &replacement).unwrap();
    rename_schedule_payee(&conn, "Premium", "Premium Plus").unwrap();
    update_schedule_next_date(&conn, "first", "2025-02-01").unwrap();

    let schedules = load_scheduled_transactions(&conn).unwrap();
    assert_eq!(schedules[0].id, "first");
    assert_eq!(schedules[0].description, "Premium Plus");
    assert_eq!(schedules[0].amount, dec!(-22.99));

    save_schedule_match(&conn, "first", "transaction-1").unwrap();
    save_schedule_match(&conn, "first", "transaction-1").unwrap();
    ignore_recurring_suggestion(&conn, "suggestion-1").unwrap();
    ignore_recurring_suggestion(&conn, "suggestion-1").unwrap();
    assert_eq!(load_matched_transaction_ids(&conn).unwrap().len(), 1);
    assert_eq!(load_ignored_recurring_suggestions(&conn).unwrap().len(), 1);

    delete_scheduled_transaction(&conn, "Missing").unwrap();
    delete_scheduled_transaction(&conn, "second").unwrap();
    assert_eq!(load_scheduled_transactions(&conn).unwrap().len(), 1);
}

#[test]
fn candidate_transactions_sort_by_date_proximity() {
    let conn = setup_test_db();
    insert_tx(&conn, "five-after", "Bank", "2025-02-20", -15.99);
    insert_tx(&conn, "one-before", "Bank", "2025-02-14", -15.99);
    insert_tx(&conn, "five-before", "Bank", "2025-02-10", -15.99);

    let schedule = schedule("schedule", "2025-02-15", Recurrence::Monthly(15));
    let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
    assert_eq!(candidates.len(), 3);
    assert_eq!(candidates[0].id, "one-before");
}
