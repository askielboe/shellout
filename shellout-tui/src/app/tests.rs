use super::*;
use crate::action::{Action, BulkBudgetOption, UndoAction};
use crate::components::budget::BudgetView;
use crate::models::{Account, Recurrence, ScheduledTransaction, Transaction};
use crate::navigation::ListNavigable;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend, layout::Rect, text::Line};
use rusqlite::{Connection, params};
use rust_decimal_macros::dec;
use std::collections::HashMap;
use std::path::PathBuf;
use tempfile::TempDir;

use shellout_core::db::init_db;

const DRAW_WIDTH: u16 = 160;
const DRAW_HEIGHT: u16 = 50;

fn draw_app(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(DRAW_WIDTH, DRAW_HEIGHT)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

fn plain_key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn control_key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::CONTROL)
}

fn create_test_transaction(
    id: &str,
    account: &str,
    date: &str,
    category: &str,
    amount: rust_decimal::Decimal,
) -> Transaction {
    Transaction {
        id: id.to_string(),
        account_name: account.to_string(),
        date: date.to_string(),
        description: format!("Test {}", id),
        category_name: category.to_string(),
        user_category: None,
        amount,
        currency: "DKK".to_string(),
        cleared: false,
        next_month: false,
        notes: None,
    }
}

#[test]
fn test_app_new_initializes_concrete_views() {
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.db");
    let conn = Connection::open(&db_path).unwrap();
    init_db(&conn).unwrap();
    shellout_core::db::save_budget(&conn, "Food", "2025-01", dec!(500)).unwrap();

    let app = App::new(AppConfig {
        repo: crate::repository::SqliteRepository::new(
            db_path,
            crate::config::LocalConfig::default(),
        ),
        transactions: vec![],
        accounts: vec![],
        archived: vec![],
        account_order: vec![],
        category_order: vec!["Food".to_string()],
        hidden_categories: vec![],
        ignored_categories: vec![],
        inflow_categories: vec![],
        folded_headers: vec![],
        schedules: vec![],
        panel_sizes: (30, 40),
        budget_start_date: Some("2025-01".to_string()),
        buffer_target: Some("1000".to_string()),
        last_sync: None,
        matched_ids: HashSet::new(),
        ignored_suggestions: HashSet::new(),
    });

    assert_eq!(
        app.settings_view.budget_start_date.as_deref(),
        Some("2025-01")
    );
    assert_eq!(app.budget_view.all_budgets["2025-01"]["Food"], dec!(500));
    assert!(app.schedule_view.schedules.is_empty());
}

fn build_test_app(
    transactions: Vec<Transaction>,
    view_mode: ViewMode,
    focus: Focus,
) -> (App, PathBuf, TempDir) {
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.db");
    let conn = Connection::open(&db_path).unwrap();
    init_db(&conn).unwrap();

    for transaction in &transactions {
        let amount: f64 = transaction.amount.try_into().unwrap();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, currency, cleared, reconciled, next_month)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10)",
            params![
                transaction.id,
                transaction.account_name,
                transaction.date,
                transaction.description,
                transaction.category_name,
                transaction.user_category,
                amount,
                transaction.currency,
                transaction.cleared as i32,
                transaction.next_month as i32
            ],
        )
        .unwrap();
    }

    let repo = crate::repository::SqliteRepository::new(
        db_path.clone(),
        crate::config::LocalConfig::default(),
    );
    let len = transactions.len();
    let filtered: Vec<usize> = (0..len).collect();
    let budget_view = BudgetView::new(
        &transactions,
        &[],
        &[],
        vec![],
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );
    let category_panel_open = matches!(view_mode, ViewMode::Budget);

    let app = App {
        repo,
        all_transactions: transactions,
        filtered_indices: filtered,
        archived_account_names: vec![],
        budget_start_date: None,
        buffer_target: None,
        view_mode,
        focus,
        panel_open: false,
        category_panel_open,
        hide_cleared: false,
        transaction_filter: FilterState::new(),
        transactions_view: crate::components::transactions::TransactionsView::new(len),
        category_panel_view: crate::components::transactions::TransactionsView::new(0)
            .with_columns(ColumnVisibility::compact()),
        account_panel: crate::components::account_panel::AccountPanel::new(vec![], vec![], vec![]),
        budget_view,
        schedule_view: crate::components::schedule::ScheduleView::new(vec![]),
        settings_view: crate::components::settings::SettingsView::new(None, None),
        active_modal: ActiveModal::None,
        category_picker_target_index: None,
        category_picker_bulk_indices: None,
        last_repeatable_action: None,
        left_panel_width: 30,
        right_panel_width: 40,
        drag_state: DragState::None,
        undo_stack: Vec::new(),
        redo_stack: Vec::new(),
        pending_nav_key: None,
        navigation_history: NavigationHistory::new(50),
        component_areas: ComponentAreas::default(),
        import_state: ImportState::with_last_sync(None),
        synci_sync_rx: None,
        suggestion_req_tx: None,
        suggestion_res_rx: None,
        suggestion_pending: HashSet::new(),
        suggestion_snapshot_dirty: true,
        notification_queue: NotificationQueue::new(),
        status_message: StatusMessage::default(),
        matched_ids_cache: HashSet::new(),
        ignored_suggestions_cache: HashSet::new(),
    };
    (app, db_path, temp_dir)
}

fn create_test_app_with_transactions(transactions: Vec<Transaction>) -> (App, PathBuf, TempDir) {
    build_test_app(transactions, ViewMode::Budget, Focus::CategoryPanel)
}

fn create_test_app_with_db(transactions: Vec<Transaction>) -> (App, PathBuf, TempDir) {
    build_test_app(transactions, ViewMode::Transactions, Focus::Main)
}

#[test]
fn test_app_draws_view_and_panel_matrix() {
    let transactions = vec![create_test_transaction(
        "1",
        "Checking",
        "2025-01-15",
        "Food",
        dec!(-42),
    )];
    let (mut app, _, _temp) = build_test_app(transactions, ViewMode::Transactions, Focus::Main);
    app.budget_view.go_to_month(
        "2025-01",
        &app.all_transactions,
        &app.archived_account_names,
    );

    let full = Rect::new(0, 0, 160, 49);
    let left = Rect::new(0, 0, 30, 49);
    let after_left = Rect::new(30, 0, 130, 49);
    let before_right = Rect::new(0, 0, 120, 49);
    let middle = Rect::new(30, 0, 90, 49);
    let right = Rect::new(120, 0, 40, 49);
    let cases = [
        (
            ViewMode::Transactions,
            false,
            false,
            None,
            full,
            None,
            "Transactions (1)",
            "/: filter",
        ),
        (
            ViewMode::Transactions,
            true,
            false,
            Some(left),
            after_left,
            None,
            "Transactions (1)",
            "/: filter",
        ),
        (
            ViewMode::Budget,
            false,
            false,
            None,
            full,
            None,
            "Budget",
            "F1: help",
        ),
        (
            ViewMode::Budget,
            true,
            false,
            Some(left),
            after_left,
            None,
            "Budget",
            "F1: help",
        ),
        (
            ViewMode::Budget,
            false,
            true,
            None,
            before_right,
            Some(right),
            "Spending History",
            "Transactions (2025-01)",
        ),
        (
            ViewMode::Budget,
            true,
            true,
            Some(left),
            middle,
            Some(right),
            "Spending History",
            "Transactions (2025-01)",
        ),
        (
            ViewMode::Schedule,
            false,
            false,
            None,
            full,
            None,
            "Schedule (0)",
            "n: new",
        ),
        (
            ViewMode::Schedule,
            true,
            false,
            Some(left),
            after_left,
            None,
            "Schedule (0)",
            "n: new",
        ),
        (
            ViewMode::Settings,
            false,
            false,
            None,
            full,
            None,
            "Settings",
            "Enter: edit",
        ),
        (
            ViewMode::Settings,
            true,
            false,
            Some(left),
            after_left,
            None,
            "Settings",
            "Enter: edit",
        ),
    ];

    for (
        view_mode,
        panel_open,
        category_panel_open,
        expected_account,
        expected_main,
        expected_category,
        view_marker,
        footer_marker,
    ) in cases
    {
        app.view_mode = view_mode;
        app.panel_open = panel_open;
        app.category_panel_open = category_panel_open;
        let screen = draw_app(&mut app);

        assert_eq!(app.component_areas.account_panel, expected_account);
        assert_eq!(app.component_areas.main_view, Some(expected_main));
        assert_eq!(app.component_areas.category_panel, expected_category);
        assert!(screen.contains(view_marker), "missing {view_marker}");
        assert!(screen.contains(footer_marker), "missing {footer_marker}");
    }
}

#[test]
fn test_app_draws_every_modal() {
    let reference = create_test_transaction("1", "Checking", "2025-01-15", "Food", dec!(-42));
    let mut similar = reference.clone();
    similar.id = "2".to_string();
    let similar_transactions = vec![reference.clone(), similar];
    let (mut app, _, _temp) =
        build_test_app(vec![reference.clone()], ViewMode::Transactions, Focus::Main);

    let cases = vec![
        (
            ActiveModal::CategoryPicker(CategoryPickerModal::new(vec!["Food".into()], None, &[])),
            "Set Category",
            "Type to search",
        ),
        (
            ActiveModal::TextEditor(TextEditorModal::new(
                crate::modals::TextEditorKind::Category,
            )),
            "New Category",
            "Type category name",
        ),
        (
            ActiveModal::BudgetEditor(BudgetEditorModal::new(
                "Food".into(),
                Some(dec!(100)),
                Some(dec!(80)),
                dec!(90),
                Some(dec!(75)),
            )),
            "Avg (12mo)",
            "Type: manual",
        ),
        (
            ActiveModal::BulkBudgetPicker(crate::modals::bulk_budget_picker::new()),
            "Bulk Budget",
            "quick select",
        ),
        (
            ActiveModal::CategoryDeletePicker(crate::modals::category_delete_picker::new(
                "Food".into(),
            )),
            "Delete \"Food\"",
            "quick select",
        ),
        (
            ActiveModal::ScheduleEditor(Box::new(ScheduleEditorModal::new(
                vec!["Food".into()],
                vec!["Merchant".into()],
            ))),
            "New Schedule",
            "next field",
        ),
        (
            ActiveModal::TransactionMatcher(TransactionMatcherModal::new(
                "schedule-1".into(),
                vec![reference.clone()],
            )),
            "Match Transaction",
            "Enter: match",
        ),
        (
            ActiveModal::TargetEditor(TargetEditorModal::new(
                "Food".into(),
                Some(dec!(1000)),
                Some("2025-12"),
                None,
            )),
            "Target: Food",
            "switch field",
        ),
        (
            ActiveModal::SimilarTransactions(Box::new(SimilarTransactionsModal::new(
                &reference,
                &similar_transactions,
            ))),
            "Similar to:",
            "visual",
        ),
        (
            ActiveModal::ScrollableText(ScrollableTextModal::new(
                vec![Line::from("body")],
                " Coverage Help ",
                50,
                10,
                "close modal",
            )),
            "Coverage Help",
            "close modal",
        ),
        (
            ActiveModal::Confirm(ConfirmModal::new(
                "Confirm".into(),
                "Continue?".into(),
                Action::Noop,
            )),
            "Confirm",
            "yes",
        ),
    ];

    for (modal, popup_marker, footer_marker) in cases {
        app.active_modal = modal;
        let screen = draw_app(&mut app);
        assert!(screen.contains(popup_marker), "missing {popup_marker}");
        assert!(screen.contains(footer_marker), "missing {footer_marker}");
    }
}

#[test]
fn test_global_key_routing_table() {
    let (mut app, _, _temp) = create_test_app_with_db(vec![]);
    let cases = [
        (control_key(KeyCode::Char('q')), false, Action::Quit),
        (plain_key(KeyCode::Esc), false, Action::ClosePanel),
        (plain_key(KeyCode::Tab), true, Action::SwitchFocus),
        (plain_key(KeyCode::BackTab), true, Action::SwitchFocus),
        (plain_key(KeyCode::Left), false, Action::NavigateLeft),
        (plain_key(KeyCode::Right), false, Action::NavigateRight),
        (control_key(KeyCode::Char('h')), false, Action::FocusLeft),
        (control_key(KeyCode::Char('l')), false, Action::FocusRight),
        (plain_key(KeyCode::Char('?')), false, Action::OpenHelp),
        (plain_key(KeyCode::Char('u')), false, Action::Undo),
        (control_key(KeyCode::Char('r')), false, Action::Redo),
        (control_key(KeyCode::Char('o')), false, Action::JumpBack),
        (control_key(KeyCode::Char('i')), false, Action::JumpForward),
        (plain_key(KeyCode::Tab), false, Action::Noop),
    ];

    for (key, panel_open, expected) in cases {
        app.panel_open = panel_open;
        assert_eq!(app.map_key_to_action(key), expected);
    }
}

#[test]
fn test_context_key_routing_tables() {
    let transaction = create_test_transaction("1", "Checking", "2025-01-15", "Food", dec!(-42));
    let (mut app, _, _temp) =
        build_test_app(vec![transaction], ViewMode::Transactions, Focus::Main);
    app.transactions_view.select(0);

    let transaction_cases = [
        ('h', Action::FocusLeft),
        ('l', Action::FocusRight),
        ('c', Action::OpenCategoryPicker),
        (' ', Action::ToggleCleared),
        ('m', Action::ToggleNextMonth),
        ('H', Action::ToggleHideCleared),
        ('s', Action::OpenSimilarTransactions),
        ('S', Action::OpenScheduleEditorFromTransaction),
        ('r', Action::OpenRenamePayee("Test 1".into())),
        ('e', Action::OpenEditNote("1".into())),
        (
            'o',
            Action::CycleTransactionSort(
                crate::components::transactions::TransactionSortColumn::Payee,
            ),
        ),
        (
            'O',
            Action::CycleTransactionSort(
                crate::components::transactions::TransactionSortColumn::Date,
            ),
        ),
        ('.', Action::Repeat),
    ];
    for (key, expected) in transaction_cases {
        assert_eq!(
            app.map_key_to_action(plain_key(KeyCode::Char(key))),
            expected
        );
    }

    app.focus = Focus::Accounts;
    app.account_panel = crate::components::account_panel::AccountPanel::new(
        vec![Account {
            name: "Checking".into(),
            balance: dec!(100),
            currency: "DKK".into(),
        }],
        vec![],
        vec![],
    );
    for (key, expected) in [
        ('J', Action::MoveDown),
        ('K', Action::MoveUp),
        ('h', Action::FocusLeft),
        ('l', Action::FocusRight),
        ('A', Action::ToggleArchive),
    ] {
        assert_eq!(
            app.map_key_to_action(plain_key(KeyCode::Char(key))),
            expected
        );
    }
    assert_eq!(
        app.map_key_to_action(plain_key(KeyCode::Enter)),
        Action::SelectItem
    );

    app.view_mode = ViewMode::Budget;
    app.focus = Focus::Main;
    app.budget_view.go_to_month(
        "2025-01",
        &app.all_transactions,
        &app.archived_account_names,
    );
    assert_eq!(app.budget_view.selected_category(), Some("Food"));
    let budget_cases = [
        (KeyCode::Char('J'), Action::MoveDown),
        (KeyCode::Char('K'), Action::MoveUp),
        (KeyCode::Char('n'), Action::OpenCategoryEditor),
        (KeyCode::Char('N'), Action::OpenHeaderEditor),
        (KeyCode::Char('x'), Action::ConfirmDeleteCategory),
        (KeyCode::Char('b'), Action::OpenBudgetEditor),
        (KeyCode::Char('B'), Action::OpenBulkBudgetPicker),
        (KeyCode::Char('t'), Action::OpenTargetEditor),
        (KeyCode::Char('H'), Action::ToggleHidden),
        (KeyCode::Char('I'), Action::ToggleIgnored),
        (KeyCode::Char('O'), Action::ToggleInflowCategory),
        (KeyCode::F(1), Action::OpenBudgetHelp),
        (KeyCode::Char('.'), Action::GoToCurrentMonth),
        (KeyCode::Char(' '), Action::ApproveCategoryTransactions),
        (
            KeyCode::Char('r'),
            Action::OpenRenameCategory("Food".into()),
        ),
        (KeyCode::Enter, Action::ToggleCategoryPanel),
    ];
    for (key, expected) in budget_cases {
        assert_eq!(app.map_key_to_action(plain_key(key)), expected);
    }

    app.focus = Focus::CategoryPanel;
    app.reset_category_panel();
    for (key, expected) in [
        ('h', Action::FocusLeft),
        ('l', Action::FocusRight),
        ('c', Action::OpenCategoryPicker),
        (' ', Action::ToggleCleared),
        ('m', Action::ToggleNextMonth),
        ('S', Action::OpenScheduleEditorFromTransaction),
        ('e', Action::OpenEditNote("1".into())),
        ('.', Action::Repeat),
    ] {
        assert_eq!(
            app.map_key_to_action(plain_key(KeyCode::Char(key))),
            expected
        );
    }
    assert_eq!(
        app.map_key_to_action(plain_key(KeyCode::Enter)),
        Action::NavigateToTransaction("1".into())
    );

    app.view_mode = ViewMode::Schedule;
    app.focus = Focus::Main;
    app.schedule_view =
        crate::components::schedule::ScheduleView::new(vec![ScheduledTransaction {
            id: "schedule-1".into(),
            description: "Rent".into(),
            category: "Housing".into(),
            amount: dec!(-1000),
            currency: "DKK".into(),
            recurrence: Recurrence::Monthly(1),
            next_date: "2025-02-01".into(),
            created_at: "2025-01-01".into(),
        }]);
    let schedule_cases = [
        ('h', Action::FocusLeft),
        ('l', Action::FocusRight),
        ('n', Action::OpenScheduleEditor),
        ('e', Action::EditSchedule),
        ('x', Action::ConfirmDeleteSchedule),
        ('m', Action::OpenTransactionMatcher),
        ('r', Action::OpenRenameSchedulePayee("Rent".into())),
        (
            'o',
            Action::CycleScheduleSort(crate::components::schedule::ScheduleSortColumn::Payee),
        ),
        (
            'O',
            Action::CycleScheduleSort(crate::components::schedule::ScheduleSortColumn::NextDate),
        ),
    ];
    for (key, expected) in schedule_cases {
        assert_eq!(
            app.map_key_to_action(plain_key(KeyCode::Char(key))),
            expected
        );
    }
}

#[test]
fn test_stateful_key_precedence() {
    let transaction = create_test_transaction("1", "Checking", "2025-01-15", "Food", dec!(-42));
    let (mut app, _, _temp) =
        build_test_app(vec![transaction], ViewMode::Transactions, Focus::Main);
    app.transactions_view.select(0);
    app.account_panel
        .select_view(crate::components::account_panel::ViewSelection::Transactions);

    app.transaction_filter.activate();
    assert_eq!(
        app.map_key_to_action(plain_key(KeyCode::Char('c'))),
        Action::Noop
    );
    assert_eq!(app.transaction_filter.query(), "c");
    assert_eq!(
        app.map_key_to_action(plain_key(KeyCode::Enter)),
        Action::Noop
    );
    assert!(!app.transaction_filter.is_editing());
    assert_eq!(app.map_key_to_action(plain_key(KeyCode::Esc)), Action::Noop);
    assert!(!app.transaction_filter.has_filter());

    app.transactions_view.enter_visual_mode();
    assert_eq!(app.map_key_to_action(plain_key(KeyCode::Esc)), Action::Noop);
    assert!(!app.transactions_view.is_visual_mode());
    app.transactions_view.enter_visual_mode();
    for (key, expected) in [
        ('c', Action::OpenCategoryPickerBulk),
        (' ', Action::ToggleClearedBulk),
        ('m', Action::ToggleNextMonthBulk),
    ] {
        assert_eq!(
            app.map_key_to_action(plain_key(KeyCode::Char(key))),
            expected
        );
    }

    app.view_mode = ViewMode::Budget;
    app.focus = Focus::Main;
    app.budget_view.filter.activate();
    assert_eq!(
        app.map_key_to_action(plain_key(KeyCode::Char('z'))),
        Action::Noop
    );
    assert_eq!(app.budget_view.filter.query(), "z");
    assert_eq!(app.map_key_to_action(plain_key(KeyCode::Esc)), Action::Noop);

    app.view_mode = ViewMode::Schedule;
    app.schedule_view.filter.activate();
    assert_eq!(
        app.map_key_to_action(plain_key(KeyCode::Char('z'))),
        Action::Noop
    );
    assert_eq!(app.schedule_view.filter.query(), "z");
    assert_eq!(
        app.map_key_to_action(control_key(KeyCode::Char('q'))),
        Action::Quit
    );

    app.view_mode = ViewMode::Settings;
    app.settings_view = crate::components::settings::SettingsView::new(None, None);
    assert_eq!(
        app.map_key_to_action(plain_key(KeyCode::Enter)),
        Action::Noop
    );
    for c in "2025-01-01".chars() {
        assert_eq!(
            app.map_key_to_action(plain_key(KeyCode::Char(c))),
            Action::Noop
        );
    }
    assert_eq!(
        app.map_key_to_action(plain_key(KeyCode::Enter)),
        Action::SaveBudgetStartDate(Some("2025-01-01".into()))
    );
    assert_eq!(
        app.map_key_to_action(plain_key(KeyCode::Char('x'))),
        Action::SaveBudgetStartDate(None)
    );
}

#[test]
fn test_category_panel_navigate_down() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
        create_test_transaction("3", "Bank", "2025-01-03", "Food", dec!(-20)),
    ];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    let count = app.category_panel_transactions().len();
    assert!(count >= 2, "Need at least 2 transactions for this test");
    app.reset_category_panel();

    assert_eq!(app.category_panel_view.selected_index(), Some(0));
    app.category_panel_view.navigate_down();
    assert_eq!(app.category_panel_view.selected_index(), Some(1));
    app.category_panel_view.navigate_down();
    assert_eq!(
        app.category_panel_view.selected_index(),
        Some(2.min(count - 1))
    );
}

#[test]
fn test_category_panel_navigate_down_at_boundary() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    let count = app.category_panel_transactions().len();
    app.reset_category_panel();
    app.category_panel_view.select(count.saturating_sub(1));
    app.category_panel_view.navigate_down();
    assert_eq!(
        app.category_panel_view.selected_index(),
        Some(count.saturating_sub(1))
    );
}

#[test]
fn test_category_panel_navigate_up() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
        create_test_transaction("3", "Bank", "2025-01-03", "Food", dec!(-20)),
    ];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    let count = app.category_panel_transactions().len();
    assert!(count >= 2, "Need at least 2 transactions for this test");
    app.reset_category_panel();

    app.category_panel_view.select(count - 1);
    app.category_panel_view.navigate_up();
    assert_eq!(app.category_panel_view.selected_index(), Some(count - 2));
}

#[test]
fn test_category_panel_navigate_up_at_boundary() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }
    app.reset_category_panel();

    assert_eq!(app.category_panel_view.selected_index(), Some(0));
    app.category_panel_view.navigate_up();
    assert_eq!(app.category_panel_view.selected_index(), Some(0));
}

#[test]
fn test_category_panel_navigate_empty() {
    let (mut app, _, _temp) = create_test_app_with_transactions(vec![]);
    app.reset_category_panel();

    app.category_panel_view.navigate_down();
    assert_eq!(app.category_panel_view.selected_index(), None);
    app.category_panel_view.navigate_up();
    assert_eq!(app.category_panel_view.selected_index(), None);
}

#[test]
fn test_category_panel_transactions_filters_by_category() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Transport", dec!(-30)),
        create_test_transaction("3", "Bank", "2025-01-03", "Food", dec!(-20)),
    ];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    let panel_transactions = app.category_panel_transactions();
    assert!(panel_transactions.len() <= 3);
}

#[test]
fn test_category_panel_selected_transaction() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    let count = app.category_panel_transactions().len();
    if count > 0 {
        app.reset_category_panel();
        app.category_panel_view.select(0);
        let first_id = app
            .category_panel_selected_transaction()
            .map(|t| t.id.clone());
        assert!(first_id.is_some());

        if count > 1 {
            app.category_panel_view.select(1);
            let second_id = app
                .category_panel_selected_transaction()
                .map(|t| t.id.clone());
            assert!(second_id.is_some());
            assert_ne!(first_id, second_id);
        }
    }
}

#[test]
fn test_transaction_selection_maps_display_rows_to_all_indices() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-10)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-20)),
        create_test_transaction("3", "Bank", "2025-01-03", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.filtered_indices = vec![0, 2];
    app.transactions_view.update_count(2);
    app.refresh_transaction_sort();
    app.transactions_view.select(0);

    assert_eq!(app.selected_transaction_all_idx(), Some(2));
    assert_eq!(app.selected_transaction().map(|t| t.id.as_str()), Some("3"));

    app.transactions_view.enter_visual_mode();
    app.transactions_view.navigate_down();
    assert_eq!(app.get_selected_all_indices(), vec![2, 0]);
}

#[test]
fn test_navigate_to_transaction_respects_display_sort() {
    let mut transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-10)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-20)),
        create_test_transaction("3", "Bank", "2025-01-03", "Food", dec!(-30)),
    ];
    transactions[0].description = "Zulu".into();
    transactions[1].description = "Alpha".into();
    transactions[2].description = "Mike".into();
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view
        .cycle_sort(crate::components::transactions::TransactionSortColumn::Payee);
    app.refresh_transaction_sort();

    app.handle_action(Action::NavigateToTransaction("1".into()))
        .unwrap();

    assert_eq!(app.selected_transaction().map(|t| t.id.as_str()), Some("1"));
}

#[test]
fn test_category_panel_shows_next_month_transactions() {
    // Transaction dated in January but moved to February budget
    let mut tx_next_month = create_test_transaction("1", "Bank", "2025-01-15", "Food", dec!(-50));
    tx_next_month.next_month = true;

    // Normal transaction in January
    let tx_normal = create_test_transaction("2", "Bank", "2025-01-10", "Food", dec!(-30));

    let transactions = vec![tx_next_month, tx_normal];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    // Select Food category and view January
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
        // Find and select Food category
        for (idx, item) in budget.items.iter().enumerate() {
            if let crate::components::budget::BudgetItem::Category(cs) = item
                && cs.category == "Food"
            {
                budget.table_state.select(Some(idx));
                break;
            }
        }
    }

    // Both transactions should be visible in January:
    // - tx_normal: effective_month is "2025-01"
    // - tx_next_month: dated in "2025-01" with next_month=true
    let panel_transactions = app.category_panel_transactions();
    assert_eq!(panel_transactions.len(), 2);

    // Verify we can find both transactions
    let ids: Vec<&str> = panel_transactions.iter().map(|t| t.id.as_str()).collect();
    assert!(ids.contains(&"1")); // next_month transaction
    assert!(ids.contains(&"2")); // normal transaction
}

#[test]
fn test_category_panel_count_updates_after_recategorize() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
        create_test_transaction("3", "Bank", "2025-01-03", "Transport", dec!(-20)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
        let food_idx = budget
                .items
                .iter()
                .position(|i| {
                    matches!(i, crate::components::budget::BudgetItem::Category(s) if s.category == "Food")
                })
                .unwrap();
        budget.table_state.select(Some(food_idx));
    }

    let initial_count = app.category_panel_transactions().len();
    assert_eq!(initial_count, 2);

    app.reset_category_panel();
    app.category_panel_view.select(0);
    app.focus = Focus::CategoryPanel;

    app.handle_action(Action::ApplyCategory("Transport".to_string()))
        .unwrap();

    {
        let budget = &mut app.budget_view;
        let food_idx = budget
                .items
                .iter()
                .position(|i| {
                    matches!(i, crate::components::budget::BudgetItem::Category(s) if s.category == "Food")
                })
                .unwrap();
        budget.table_state.select(Some(food_idx));
    }

    let new_count = app.category_panel_transactions().len();
    assert_eq!(new_count, 1);
}

#[test]
fn test_budget_refresh_after_category_change() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    let food_spending_before = app
        .budget_view
        .items
        .iter()
        .find(|i| matches!(i, crate::components::budget::BudgetItem::Category(s) if s.category == "Food"))
        .map(|i| match i {
            crate::components::budget::BudgetItem::Category(s) => s.outflow,
            _ => dec!(0),
        });
    assert_eq!(food_spending_before, Some(dec!(80)));

    app.all_transactions[0].user_category = Some("Transport".to_string());

    {
        let budget = &mut app.budget_view;
        budget.refresh(&app.all_transactions, &app.archived_account_names);
    }

    let food_spending_after = app
        .budget_view
        .items
        .iter()
        .find(|i| matches!(i, crate::components::budget::BudgetItem::Category(s) if s.category == "Food"))
        .map(|i| match i {
            crate::components::budget::BudgetItem::Category(s) => s.outflow,
            _ => dec!(0),
        });
    assert_eq!(food_spending_after, Some(dec!(30)));
}

#[test]
fn test_undo_empty_stack_is_noop() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    assert!(app.undo_stack.is_empty());
    app.undo_stack.pop();
    assert!(app.undo_stack.is_empty());
}

#[test]
fn test_undo_category_change() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    app.all_transactions[0].user_category = Some("Transport".to_string());
    app.undo_stack.push(UndoAction::SetCategory {
        transaction_id: "1".to_string(),
        old_category: None,
    });

    assert_eq!(
        app.all_transactions[0].user_category,
        Some("Transport".to_string())
    );

    let undo_action = app.undo_stack.pop().unwrap();
    if let UndoAction::SetCategory {
        transaction_id,
        old_category,
    } = undo_action
        && let Some(tx) = app
            .all_transactions
            .iter_mut()
            .find(|t| t.id == transaction_id)
    {
        tx.user_category = old_category;
    }

    assert_eq!(app.all_transactions[0].user_category, None);
}

#[test]
fn test_undo_cleared_toggle() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    app.all_transactions[0].cleared = true;
    app.undo_stack.push(UndoAction::SetCleared {
        transaction_id: "1".to_string(),
        old_cleared: false,
    });

    assert!(app.all_transactions[0].cleared);

    let undo_action = app.undo_stack.pop().unwrap();
    if let UndoAction::SetCleared {
        transaction_id,
        old_cleared,
    } = undo_action
        && let Some(tx) = app
            .all_transactions
            .iter_mut()
            .find(|t| t.id == transaction_id)
    {
        tx.cleared = old_cleared;
    }

    assert!(!app.all_transactions[0].cleared);
}

#[test]
fn test_undo_next_month_toggle() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    app.all_transactions[0].next_month = true;
    app.undo_stack.push(UndoAction::SetNextMonth {
        transaction_id: "1".to_string(),
        old_next_month: false,
    });

    assert!(app.all_transactions[0].next_month);

    let undo_action = app.undo_stack.pop().unwrap();
    if let UndoAction::SetNextMonth {
        transaction_id,
        old_next_month,
    } = undo_action
        && let Some(tx) = app
            .all_transactions
            .iter_mut()
            .find(|t| t.id == transaction_id)
    {
        tx.next_month = old_next_month;
    }

    assert!(!app.all_transactions[0].next_month);
}

#[test]
fn test_undo_batch_reverses_all() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    app.all_transactions[0].cleared = true;
    app.all_transactions[1].cleared = true;
    app.undo_stack.push(UndoAction::Batch(vec![
        UndoAction::SetCleared {
            transaction_id: "1".to_string(),
            old_cleared: false,
        },
        UndoAction::SetCleared {
            transaction_id: "2".to_string(),
            old_cleared: false,
        },
    ]));

    assert!(app.all_transactions[0].cleared);
    assert!(app.all_transactions[1].cleared);

    let undo_action = app.undo_stack.pop().unwrap();
    if let UndoAction::Batch(actions) = undo_action {
        for action in actions.into_iter().rev() {
            if let UndoAction::SetCleared {
                transaction_id,
                old_cleared,
            } = action
                && let Some(tx) = app
                    .all_transactions
                    .iter_mut()
                    .find(|t| t.id == transaction_id)
            {
                tx.cleared = old_cleared;
            }
        }
    }

    assert!(!app.all_transactions[0].cleared);
    assert!(!app.all_transactions[1].cleared);
}

#[test]
fn test_redo_empty_stack_is_noop() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    assert!(app.redo_stack.is_empty());
    app.redo_stack.pop();
    assert!(app.redo_stack.is_empty());
}

#[test]
fn test_redo_restores_change() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    app.all_transactions[0].cleared = false;
    app.redo_stack.push(UndoAction::SetCleared {
        transaction_id: "1".to_string(),
        old_cleared: true,
    });

    assert!(!app.all_transactions[0].cleared);

    let redo_action = app.redo_stack.pop().unwrap();
    if let UndoAction::SetCleared {
        transaction_id,
        old_cleared,
    } = redo_action
        && let Some(tx) = app
            .all_transactions
            .iter_mut()
            .find(|t| t.id == transaction_id)
    {
        tx.cleared = old_cleared;
    }

    assert!(app.all_transactions[0].cleared);
}

#[test]
fn test_new_change_clears_redo_stack() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);

    app.redo_stack.push(UndoAction::SetCleared {
        transaction_id: "1".to_string(),
        old_cleared: true,
    });
    assert!(!app.redo_stack.is_empty());

    app.redo_stack.clear();
    app.undo_stack.push(UndoAction::SetCleared {
        transaction_id: "1".to_string(),
        old_cleared: false,
    });

    assert!(app.redo_stack.is_empty());
}

#[test]
fn test_handle_action_apply_category_updates_memory() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ApplyCategory("Transport".to_string()))
        .unwrap();

    assert_eq!(
        app.all_transactions[0].user_category,
        Some("Transport".to_string())
    );
}

#[test]
fn test_apply_category_resolves_main_and_explicit_targets() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "", dec!(-10)),
        create_test_transaction("2", "Bank", "2025-01-02", "", dec!(-20)),
        create_test_transaction("3", "Bank", "2025-01-03", "", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.filtered_indices = vec![0, 2];
    app.transactions_view.update_count(2);
    app.refresh_transaction_sort();
    app.transactions_view.select(0);

    app.handle_action(Action::ApplyCategory("Main".into()))
        .unwrap();
    assert_eq!(
        app.all_transactions[2].user_category.as_deref(),
        Some("Main")
    );
    assert_eq!(app.all_transactions[0].user_category, None);

    app.handle_action(Action::OpenCategoryPickerForTransaction(1))
        .unwrap();
    app.handle_action(Action::ApplyCategory("Explicit".into()))
        .unwrap();
    assert_eq!(
        app.all_transactions[1].user_category.as_deref(),
        Some("Explicit")
    );
}

#[test]
fn test_handle_action_apply_category_persists_to_db() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, db_path, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ApplyCategory("Transport".to_string()))
        .unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let category: Option<String> = conn
        .query_row(
            "SELECT user_category FROM transactions WHERE id = ?1",
            params!["1"],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(category, Some("Transport".to_string()));
}

#[test]
fn test_apply_category_then_repeat_applies_same_category_to_new_selection() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ApplyCategory("Transport".to_string()))
        .unwrap();
    assert_eq!(
        app.last_repeatable_action,
        Some(Action::ApplyCategory("Transport".to_string()))
    );

    app.transactions_view.select(1);
    app.handle_action(Action::Repeat).unwrap();

    assert_eq!(
        app.all_transactions[0].user_category,
        Some("Transport".to_string())
    );
    assert_eq!(
        app.all_transactions[1].user_category,
        Some("Transport".to_string())
    );
}

#[test]
fn test_repeat_is_noop_when_no_prior_action() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    assert!(app.last_repeatable_action.is_none());
    app.handle_action(Action::Repeat).unwrap();

    assert_eq!(app.all_transactions[0].user_category, None);
}

#[test]
fn test_handle_action_apply_category_creates_undo_entry() {
    let mut t = create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50));
    t.user_category = Some("Original".to_string());
    let (mut app, _, _temp) = create_test_app_with_db(vec![t]);
    app.transactions_view.select(0);

    app.handle_action(Action::ApplyCategory("Transport".to_string()))
        .unwrap();

    assert_eq!(app.undo_stack.len(), 1);
    match &app.undo_stack[0] {
        UndoAction::SetCategory {
            transaction_id,
            old_category,
        } => {
            assert_eq!(transaction_id, "1");
            assert_eq!(old_category, &Some("Original".to_string()));
        }
        _ => panic!("Expected SetCategory"),
    }
}

/// A single uncategorized transaction (id "1", index 0) to select and approve a
/// cached suggestion for. The background worker normally fills the cache; these
/// handler tests inject it directly via `insert_suggestion`.
fn approve_suggestion_fixture() -> Vec<Transaction> {
    let mut query = create_test_transaction("1", "Checking", "2025-01-02", "", dec!(-50));
    query.description = "Netto".to_string();
    vec![query]
}

#[test]
fn test_approve_suggestion_applies_cached_category_and_clears() {
    let (mut app, _, _temp) = create_test_app_with_db(approve_suggestion_fixture());
    app.transactions_view.select(0);
    app.transactions_view
        .insert_suggestion("1".to_string(), vec!["Groceries".to_string()]);

    app.handle_action(Action::ApproveSuggestion(0)).unwrap();

    assert_eq!(
        app.all_transactions[0].user_category,
        Some("Groceries".to_string())
    );
    assert!(app.all_transactions[0].cleared);
    assert_eq!(app.undo_stack.len(), 1);
    assert!(matches!(app.undo_stack[0], UndoAction::SetCategory { .. }));
    assert_eq!(
        app.last_repeatable_action,
        Some(Action::ApplyCategory("Groceries".to_string()))
    );
}

#[test]
fn test_approve_suggestion_persists_to_db() {
    let (mut app, db_path, _temp) = create_test_app_with_db(approve_suggestion_fixture());
    app.transactions_view.select(0);
    app.transactions_view
        .insert_suggestion("1".to_string(), vec!["Groceries".to_string()]);

    app.handle_action(Action::ApproveSuggestion(0)).unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let category: Option<String> = conn
        .query_row(
            "SELECT user_category FROM transactions WHERE id = ?1",
            params!["1"],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(category, Some("Groceries".to_string()));
}

#[test]
fn test_approve_suggestion_selects_correct_rank() {
    // Rank 1 (key `2`) applies the second cached suggestion.
    let (mut app, _, _temp) = create_test_app_with_db(approve_suggestion_fixture());
    app.transactions_view.select(0);
    app.transactions_view.insert_suggestion(
        "1".to_string(),
        vec!["Groceries".to_string(), "Dining".to_string()],
    );

    app.handle_action(Action::ApproveSuggestion(1)).unwrap();

    assert_eq!(
        app.all_transactions[0].user_category,
        Some("Dining".to_string())
    );
}

#[test]
fn test_approve_suggestion_advances_to_next_uncategorized() {
    // Rows in display order: 0 uncategorized, 1 categorized, 2 uncategorized.
    let mut t0 = create_test_transaction("1", "Checking", "2025-01-03", "", dec!(-50));
    t0.description = "Netto".to_string();
    let t1 = create_test_transaction("2", "Checking", "2025-01-02", "Food", dec!(-30));
    let mut t2 = create_test_transaction("3", "Checking", "2025-01-01", "", dec!(-20));
    t2.description = "Rema".to_string();
    let (mut app, _, _temp) = create_test_app_with_db(vec![t0, t1, t2]);

    app.transactions_view.select(0);
    app.transactions_view
        .insert_suggestion("1".to_string(), vec!["Groceries".to_string()]);

    app.handle_action(Action::ApproveSuggestion(0)).unwrap();

    // The categorized row 1 is skipped; the cursor lands on uncategorized row 2.
    assert_eq!(app.transactions_view.selected_index(), Some(2));
}

#[test]
fn test_apply_category_advances_to_next_uncategorized() {
    // The `c` picker path (Action::ApplyCategory) also advances the cursor to
    // the next uncategorized row, skipping the categorized one in between.
    let mut t0 = create_test_transaction("1", "Checking", "2025-01-03", "", dec!(-50));
    t0.description = "Netto".to_string();
    let t1 = create_test_transaction("2", "Checking", "2025-01-02", "Food", dec!(-30));
    let mut t2 = create_test_transaction("3", "Checking", "2025-01-01", "", dec!(-20));
    t2.description = "Rema".to_string();
    let (mut app, _, _temp) = create_test_app_with_db(vec![t0, t1, t2]);

    app.transactions_view.select(0);

    app.handle_action(Action::ApplyCategory("Groceries".to_string()))
        .unwrap();

    assert_eq!(
        app.all_transactions[0].user_category,
        Some("Groceries".to_string())
    );
    assert_eq!(app.transactions_view.selected_index(), Some(2));
}

#[test]
fn test_undo_restores_selection_after_approve_advance() {
    // Space approves row 0 and advances to row 2; undo reverts the approval AND
    // brings the cursor back to row 0.
    let mut t0 = create_test_transaction("1", "Checking", "2025-01-03", "Food", dec!(-50));
    t0.cleared = false;
    let mut t1 = create_test_transaction("2", "Checking", "2025-01-02", "Food", dec!(-30));
    t1.cleared = true;
    let mut t2 = create_test_transaction("3", "Checking", "2025-01-01", "Food", dec!(-20));
    t2.cleared = false;
    let (mut app, _, _temp) = create_test_app_with_db(vec![t0, t1, t2]);

    app.transactions_view.select(0);
    app.handle_action(Action::ToggleCleared).unwrap();
    assert_eq!(app.transactions_view.selected_index(), Some(2));

    app.handle_action(Action::Undo).unwrap();

    assert!(!app.all_transactions[0].cleared);
    assert_eq!(app.transactions_view.selected_index(), Some(0));
}

#[test]
fn test_undo_restores_selection_after_categorize_advance() {
    // The `c` picker path advances; undo reverts the category AND restores the
    // cursor to the categorized row.
    let mut t0 = create_test_transaction("1", "Checking", "2025-01-03", "", dec!(-50));
    t0.description = "Netto".to_string();
    let t1 = create_test_transaction("2", "Checking", "2025-01-02", "Food", dec!(-30));
    let mut t2 = create_test_transaction("3", "Checking", "2025-01-01", "", dec!(-20));
    t2.description = "Rema".to_string();
    let (mut app, _, _temp) = create_test_app_with_db(vec![t0, t1, t2]);

    app.transactions_view.select(0);
    app.handle_action(Action::ApplyCategory("Groceries".to_string()))
        .unwrap();
    assert_eq!(app.transactions_view.selected_index(), Some(2));

    app.handle_action(Action::Undo).unwrap();

    assert_eq!(app.all_transactions[0].user_category, None);
    assert_eq!(app.transactions_view.selected_index(), Some(0));
}

#[test]
fn test_toggle_cleared_advances_to_next_unchecked() {
    // Space approves a row and advances to the next unchecked one, skipping the
    // already-cleared row in between.
    let mut t0 = create_test_transaction("1", "Checking", "2025-01-03", "Food", dec!(-50));
    t0.cleared = false;
    let mut t1 = create_test_transaction("2", "Checking", "2025-01-02", "Food", dec!(-30));
    t1.cleared = true;
    let mut t2 = create_test_transaction("3", "Checking", "2025-01-01", "Food", dec!(-20));
    t2.cleared = false;
    let (mut app, _, _temp) = create_test_app_with_db(vec![t0, t1, t2]);

    app.transactions_view.select(0);

    app.handle_action(Action::ToggleCleared).unwrap();

    assert!(app.all_transactions[0].cleared);
    assert_eq!(app.transactions_view.selected_index(), Some(2));
}

#[test]
fn test_toggle_cleared_does_not_advance_when_unchecking() {
    // Un-approving (checked -> unchecked) leaves the cursor where it is.
    let mut t0 = create_test_transaction("1", "Checking", "2025-01-02", "Food", dec!(-50));
    t0.cleared = true;
    let mut t1 = create_test_transaction("2", "Checking", "2025-01-01", "Food", dec!(-30));
    t1.cleared = false;
    let (mut app, _, _temp) = create_test_app_with_db(vec![t0, t1]);

    app.transactions_view.select(0);

    app.handle_action(Action::ToggleCleared).unwrap();

    assert!(!app.all_transactions[0].cleared);
    assert_eq!(app.transactions_view.selected_index(), Some(0));
}

#[test]
fn test_approve_suggestion_keeps_selection_when_no_next_uncategorized() {
    // Only the selected row is uncategorized: selection stays put after approve.
    let mut t0 = create_test_transaction("1", "Checking", "2025-01-02", "", dec!(-50));
    t0.description = "Netto".to_string();
    let t1 = create_test_transaction("2", "Checking", "2025-01-01", "Food", dec!(-30));
    let (mut app, _, _temp) = create_test_app_with_db(vec![t0, t1]);

    app.transactions_view.select(0);
    app.transactions_view
        .insert_suggestion("1".to_string(), vec!["Groceries".to_string()]);

    app.handle_action(Action::ApproveSuggestion(0)).unwrap();

    assert_eq!(app.transactions_view.selected_index(), Some(0));
}

#[test]
fn test_undo_restores_selection_after_batch() {
    // A batched undo (e.g. bulk approve) restores the cursor to the first
    // transaction-affecting entry of the batch, not just single-action undos.
    let mut t0 = create_test_transaction("1", "Checking", "2025-01-03", "Food", dec!(-50));
    t0.cleared = true;
    let mut t1 = create_test_transaction("2", "Checking", "2025-01-02", "Food", dec!(-30));
    t1.cleared = true;
    let mut t2 = create_test_transaction("3", "Checking", "2025-01-01", "Food", dec!(-20));
    t2.cleared = true;
    let (mut app, _, _temp) = create_test_app_with_db(vec![t0, t1, t2]);

    // Pretend a bulk approve cleared rows 0 and 2 and left the cursor on row 2.
    app.push_undo(UndoAction::Batch(vec![
        UndoAction::SetCleared {
            transaction_id: "1".to_string(),
            old_cleared: false,
        },
        UndoAction::SetCleared {
            transaction_id: "3".to_string(),
            old_cleared: false,
        },
    ]));
    app.transactions_view.select(2);

    app.handle_action(Action::Undo).unwrap();

    assert!(!app.all_transactions[0].cleared);
    assert!(!app.all_transactions[2].cleared);
    // Cursor jumps back to the first batched row ("1" → display row 0).
    assert_eq!(app.transactions_view.selected_index(), Some(0));
}

#[test]
fn test_categorize_does_not_advance_outside_transactions_view() {
    // The cursor-advance guard: categorizing while not in the main transaction
    // list (here, the Budget view) must not move the transaction-list cursor,
    // even though row 2 is uncategorized.
    let mut t0 = create_test_transaction("1", "Checking", "2025-01-03", "", dec!(-50));
    t0.description = "Netto".to_string();
    let t1 = create_test_transaction("2", "Checking", "2025-01-02", "Food", dec!(-30));
    let mut t2 = create_test_transaction("3", "Checking", "2025-01-01", "", dec!(-20));
    t2.description = "Rema".to_string();
    let (mut app, _, _temp) = create_test_app_with_db(vec![t0, t1, t2]);

    app.transactions_view.select(0);
    app.view_mode = ViewMode::Budget;

    app.handle_action(Action::ApplyCategory("Groceries".to_string()))
        .unwrap();

    // The guard short-circuits the advance: selection stays on row 0.
    assert_eq!(app.transactions_view.selected_index(), Some(0));
}

#[test]
fn test_approve_suggestion_noop_when_already_categorized() {
    // Already-categorized rows are skipped before the cache is even consulted.
    let mut txs = approve_suggestion_fixture();
    txs[0].category_name = "Food".to_string();
    let (mut app, _, _temp) = create_test_app_with_db(txs);
    app.transactions_view.select(0);
    app.transactions_view
        .insert_suggestion("1".to_string(), vec!["Groceries".to_string()]);

    app.handle_action(Action::ApproveSuggestion(0)).unwrap();

    assert_eq!(app.all_transactions[0].user_category, None);
    assert!(app.undo_stack.is_empty());
}

#[test]
fn test_approve_suggestion_noop_when_rank_out_of_range() {
    // Only one suggestion cached; rank 2 (key `3`) is out of range.
    let (mut app, _, _temp) = create_test_app_with_db(approve_suggestion_fixture());
    app.transactions_view.select(0);
    app.transactions_view
        .insert_suggestion("1".to_string(), vec!["Groceries".to_string()]);

    app.handle_action(Action::ApproveSuggestion(2)).unwrap();

    assert_eq!(app.all_transactions[0].user_category, None);
    assert!(app.undo_stack.is_empty());
}

#[test]
fn test_approve_suggestion_noop_when_not_yet_computed() {
    // No cached suggestion (the worker hasn't returned): nothing to approve.
    let (mut app, _, _temp) = create_test_app_with_db(approve_suggestion_fixture());
    app.transactions_view.select(0);

    app.handle_action(Action::ApproveSuggestion(0)).unwrap();

    assert_eq!(app.all_transactions[0].user_category, None);
    assert!(app.undo_stack.is_empty());
}

#[test]
fn test_approve_suggestion_noop_when_nothing_selected() {
    // Empty list: nothing is selected, so the handler must not panic.
    let (mut app, _, _temp) = create_test_app_with_db(vec![]);

    app.handle_action(Action::ApproveSuggestion(0)).unwrap();

    assert!(app.all_transactions.is_empty());
    assert!(app.undo_stack.is_empty());
}

#[test]
fn test_background_worker_computes_and_caches_suggestion() {
    // End-to-end: an uncategorized "Netto" row plus a categorized "Netto"
    // neighbor. The worker should score it and cache "Groceries".
    let mut query = create_test_transaction("1", "Checking", "2025-01-02", "", dec!(-50));
    query.description = "Netto".to_string();
    let mut anchor = create_test_transaction("2", "Checking", "2025-01-01", "Groceries", dec!(-50));
    anchor.description = "Netto".to_string();
    let (mut app, _, _temp) = create_test_app_with_db(vec![query, anchor]);
    app.transactions_view.select(0);

    app.request_visible_suggestions();

    // Drain results until the worker returns (bounded wait, normally <1ms).
    let mut waited = std::time::Duration::ZERO;
    let limit = std::time::Duration::from_secs(5);
    while !app.transactions_view.has_suggestion("1") && waited < limit {
        std::thread::sleep(std::time::Duration::from_millis(10));
        waited += std::time::Duration::from_millis(10);
        app.poll_suggestions();
    }

    assert_eq!(
        app.transactions_view.cached_suggestion("1"),
        Some(&vec!["Groceries".to_string()])
    );
}

#[test]
fn test_request_visible_enqueues_all_visible_uncategorized() {
    // Two uncategorized rows ("Netto", "Rema") each with a categorized neighbor.
    // request_visible_suggestions must score the whole visible window, not just
    // the selected row, so BOTH end up cached.
    let mut netto = create_test_transaction("1", "Checking", "2025-01-04", "", dec!(-50));
    netto.description = "Netto".to_string();
    let mut rema = create_test_transaction("2", "Checking", "2025-01-03", "", dec!(-40));
    rema.description = "Rema".to_string();
    let mut netto_anchor =
        create_test_transaction("3", "Checking", "2025-01-02", "Groceries", dec!(-50));
    netto_anchor.description = "Netto".to_string();
    let mut rema_anchor =
        create_test_transaction("4", "Checking", "2025-01-01", "Household", dec!(-40));
    rema_anchor.description = "Rema".to_string();
    let (mut app, _, _temp) = create_test_app_with_db(vec![netto, rema, netto_anchor, rema_anchor]);
    app.transactions_view.select(0);

    app.request_visible_suggestions();

    let mut waited = std::time::Duration::ZERO;
    let limit = std::time::Duration::from_secs(5);
    while !(app.transactions_view.has_suggestion("1") && app.transactions_view.has_suggestion("2"))
        && waited < limit
    {
        std::thread::sleep(std::time::Duration::from_millis(10));
        waited += std::time::Duration::from_millis(10);
        app.poll_suggestions();
    }

    assert!(
        app.transactions_view.has_suggestion("1"),
        "selected uncategorized row should be cached"
    );
    assert!(
        app.transactions_view.has_suggestion("2"),
        "non-selected visible uncategorized row should also be cached"
    );
}

#[test]
fn test_footer_suggestion_hint() {
    // The footer hint surfaces for the selected uncategorized row when its
    // suggestions are cached, and is absent for a categorized selection.
    let (mut app, _, _temp) = create_test_app_with_db(approve_suggestion_fixture());
    app.transactions_view.select(0);

    assert!(
        app.transaction_suggestion_hint().is_none(),
        "no hint before the worker has cached anything"
    );

    app.transactions_view.insert_suggestion(
        "1".to_string(),
        vec!["Groceries".to_string(), "Dining".to_string()],
    );
    assert!(
        app.transaction_suggestion_hint().is_some(),
        "hint shows once the selected uncategorized row is cached"
    );

    // Categorized selection: no hint even with a cache entry.
    app.all_transactions[0].user_category = Some("Groceries".to_string());
    assert!(
        app.transaction_suggestion_hint().is_none(),
        "categorized rows have no suggestion hint"
    );
}

#[test]
fn test_transactions_digit_keys_map_to_approve_suggestion() {
    use crossterm::event::{KeyCode, KeyEvent};

    let (mut app, _, _temp) = create_test_app_with_db(approve_suggestion_fixture());
    app.transactions_view.select(0);

    assert_eq!(
        app.map_key_to_action(KeyEvent::from(KeyCode::Char('1'))),
        Action::ApproveSuggestion(0)
    );
    assert_eq!(
        app.map_key_to_action(KeyEvent::from(KeyCode::Char('2'))),
        Action::ApproveSuggestion(1)
    );
    assert_eq!(
        app.map_key_to_action(KeyEvent::from(KeyCode::Char('3'))),
        Action::ApproveSuggestion(2)
    );
}

#[test]
fn test_render_never_computes_suggestions() {
    use ratatui::{Terminal, backend::TestBackend};

    // 100 uncategorized transactions. Rendering must NEVER compute suggestions
    // (the original all-rows approach did, O(rows × history), and froze the app);
    // they are now computed off-thread and only read from the cache here.
    let txs: Vec<Transaction> = (0..100)
        .map(|i| {
            let mut t =
                create_test_transaction(&i.to_string(), "Acct", "2025-01-01", "", dec!(-50));
            t.description = format!("Merchant {}", i % 10);
            t
        })
        .collect();
    let indices: Vec<_> = (0..txs.len()).collect();
    let mut view = crate::components::transactions::TransactionsView::new(100).with_suggestions();
    view.select(0);

    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    terminal
        .draw(|f| view.render(f, f.area(), &txs, &indices, true))
        .unwrap();

    assert_eq!(
        view.suggestion_cache_len(),
        0,
        "render must not compute suggestions; the background worker does"
    );
}

#[test]
fn test_handle_action_toggle_cleared_updates_memory() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    assert!(!app.all_transactions[0].cleared);
    app.handle_action(Action::ToggleCleared).unwrap();
    assert!(app.all_transactions[0].cleared);
}

#[test]
fn test_handle_action_toggle_cleared_creates_undo_entry() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ToggleCleared).unwrap();

    assert_eq!(app.undo_stack.len(), 1);
    match &app.undo_stack[0] {
        UndoAction::SetCleared {
            transaction_id,
            old_cleared,
        } => {
            assert_eq!(transaction_id, "1");
            assert!(!old_cleared);
        }
        _ => panic!("Expected SetCleared"),
    }
}

#[test]
fn test_handle_action_toggle_next_month_updates_memory() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    assert!(!app.all_transactions[0].next_month);
    app.handle_action(Action::ToggleNextMonth).unwrap();
    assert!(app.all_transactions[0].next_month);
}

#[test]
fn test_toggle_actions_resolve_main_and_explicit_targets() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-10)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-20)),
        create_test_transaction("3", "Bank", "2025-01-03", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.filtered_indices = vec![0, 2];
    app.transactions_view.update_count(2);
    app.refresh_transaction_sort();
    app.transactions_view.select(0);

    app.handle_action(Action::ToggleCleared).unwrap();
    assert!(app.all_transactions[2].cleared);
    assert!(!app.all_transactions[0].cleared);

    app.handle_action(Action::ToggleNextMonth).unwrap();
    assert!(app.all_transactions[0].next_month);
    assert!(!app.all_transactions[2].next_month);

    app.handle_action(Action::ToggleClearedForTransaction(1))
        .unwrap();
    app.handle_action(Action::ToggleNextMonthForTransaction(1))
        .unwrap();
    assert!(app.all_transactions[1].cleared);
    assert!(app.all_transactions[1].next_month);
}

#[test]
fn test_toggle_actions_preserve_category_panel_context() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-10)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-20)),
    ];
    let (mut app, _, _temp) = create_test_app_with_transactions(transactions);
    app.budget_view.go_to_month(
        "2025-01",
        &app.all_transactions,
        &app.archived_account_names,
    );
    app.reset_category_panel();
    app.category_panel_view.select(1);
    let main_selection = app.transactions_view.selected_index();

    app.handle_action(Action::ToggleCleared).unwrap();
    app.handle_action(Action::ToggleNextMonth).unwrap();

    assert!(app.all_transactions[1].cleared);
    assert!(app.all_transactions[1].next_month);
    assert_eq!(app.transactions_view.selected_index(), main_selection);
}

#[test]
fn test_handle_action_toggle_next_month_creates_undo_entry() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ToggleNextMonth).unwrap();

    assert_eq!(app.undo_stack.len(), 1);
    match &app.undo_stack[0] {
        UndoAction::SetNextMonth {
            transaction_id,
            old_next_month,
        } => {
            assert_eq!(transaction_id, "1");
            assert!(!old_next_month);
        }
        _ => panic!("Expected SetNextMonth"),
    }
}

#[test]
fn test_handle_action_undo_reverses_category_change() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ApplyCategory("Transport".to_string()))
        .unwrap();
    assert_eq!(
        app.all_transactions[0].user_category,
        Some("Transport".to_string())
    );

    app.handle_action(Action::Undo).unwrap();
    assert_eq!(app.all_transactions[0].user_category, None);
}

#[test]
fn test_handle_action_undo_reverses_cleared_toggle() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ToggleCleared).unwrap();
    assert!(app.all_transactions[0].cleared);

    app.handle_action(Action::Undo).unwrap();
    assert!(!app.all_transactions[0].cleared);
}

#[test]
fn test_handle_action_undo_reverses_next_month_toggle() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ToggleNextMonth).unwrap();
    assert!(app.all_transactions[0].next_month);

    app.handle_action(Action::Undo).unwrap();
    assert!(!app.all_transactions[0].next_month);
}

#[test]
fn test_handle_action_redo_restores_category_change() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ApplyCategory("Transport".to_string()))
        .unwrap();
    app.handle_action(Action::Undo).unwrap();
    assert_eq!(app.all_transactions[0].user_category, None);

    app.handle_action(Action::Redo).unwrap();
    assert_eq!(
        app.all_transactions[0].user_category,
        Some("Transport".to_string())
    );
}

#[test]
fn test_handle_action_new_change_clears_redo_stack() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ApplyCategory("Transport".to_string()))
        .unwrap();
    app.handle_action(Action::Undo).unwrap();
    assert_eq!(app.redo_stack.len(), 1);

    app.handle_action(Action::ApplyCategory("Utilities".to_string()))
        .unwrap();
    assert!(app.redo_stack.is_empty());
}

#[test]
fn test_handle_action_undo_empty_stack_is_noop() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    app.handle_action(Action::Undo).unwrap();
    assert!(app.undo_stack.is_empty());
}

#[test]
fn test_handle_action_undo_persists_to_db() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, db_path, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    app.handle_action(Action::ApplyCategory("Transport".to_string()))
        .unwrap();
    app.handle_action(Action::Undo).unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let category: String = conn
        .query_row(
            "SELECT COALESCE(user_category, '') FROM transactions WHERE id = ?1",
            params!["1"],
            |row| row.get(0),
        )
        .unwrap();
    assert!(category.is_empty());
}

#[test]
fn test_handle_action_set_budget_updates_budget_view() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();

    let budget = app
        .budget_view
        .all_budgets
        .get("2025-01")
        .and_then(|m| m.get("Food"));
    assert_eq!(budget, Some(&dec!(500)));
}

#[test]
fn test_handle_action_set_budget_persists_to_db() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, db_path, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let amount: f64 = conn
        .query_row(
            "SELECT amount FROM budget_allowances WHERE category_name = ?1 AND month = ?2",
            params!["Food", "2025-01"],
            |row| row.get(0),
        )
        .unwrap();
    assert!((amount - 500.0).abs() < 0.01);
}

#[test]
fn test_handle_action_clear_budget_removes_budget() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();
    assert!(
        app.budget_view
            .all_budgets
            .get("2025-01")
            .and_then(|m| m.get("Food"))
            .is_some()
    );

    app.handle_action(Action::ClearBudget("Food".to_string()))
        .unwrap();

    let budget = app
        .budget_view
        .all_budgets
        .get("2025-01")
        .and_then(|m| m.get("Food"));
    assert!(budget.is_none());
}

#[test]
fn test_handle_action_clear_budget_persists_to_db() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, db_path, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();
    app.handle_action(Action::ClearBudget("Food".to_string()))
        .unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let count: i32 = conn
        .query_row(
            "SELECT COUNT(*) FROM budget_allowances WHERE category_name = ?1 AND month = ?2",
            params!["Food", "2025-01"],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn test_handle_action_set_budget_creates_undo_entry() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();

    assert_eq!(app.undo_stack.len(), 1);
    match &app.undo_stack[0] {
        UndoAction::SetBudget {
            category,
            month,
            old_amount,
        } => {
            assert_eq!(category, "Food");
            assert_eq!(month, "2025-01");
            assert_eq!(*old_amount, None);
        }
        _ => panic!("Expected SetBudget undo action"),
    }
}

#[test]
fn test_handle_action_set_budget_undo_entry_captures_old_value() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(300)))
        .unwrap();
    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();

    assert_eq!(app.undo_stack.len(), 2);
    match &app.undo_stack[1] {
        UndoAction::SetBudget { old_amount, .. } => {
            assert_eq!(*old_amount, Some(dec!(300)));
        }
        _ => panic!("Expected SetBudget undo action"),
    }
}

#[test]
fn test_handle_action_undo_reverses_budget_change() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();
    assert!(
        app.budget_view
            .all_budgets
            .get("2025-01")
            .and_then(|m| m.get("Food"))
            .is_some()
    );

    app.handle_action(Action::Undo).unwrap();

    let budget = app
        .budget_view
        .all_budgets
        .get("2025-01")
        .and_then(|m| m.get("Food"));
    assert!(budget.is_none());
}

#[test]
fn test_handle_action_undo_budget_restores_old_value() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(300)))
        .unwrap();
    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();
    app.handle_action(Action::Undo).unwrap();

    let budget = app
        .budget_view
        .all_budgets
        .get("2025-01")
        .and_then(|m| m.get("Food"));
    assert_eq!(budget, Some(&dec!(300)));
}

#[test]
fn test_handle_action_redo_restores_budget_change() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();
    app.handle_action(Action::Undo).unwrap();
    app.handle_action(Action::Redo).unwrap();

    let budget = app
        .budget_view
        .all_budgets
        .get("2025-01")
        .and_then(|m| m.get("Food"));
    assert_eq!(budget, Some(&dec!(500)));
}

#[test]
fn test_handle_action_clear_budget_creates_undo_entry() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();
    app.undo_stack.clear();
    app.handle_action(Action::ClearBudget("Food".to_string()))
        .unwrap();

    assert_eq!(app.undo_stack.len(), 1);
    match &app.undo_stack[0] {
        UndoAction::SetBudget {
            category,
            month,
            old_amount,
        } => {
            assert_eq!(category, "Food");
            assert_eq!(month, "2025-01");
            assert_eq!(*old_amount, Some(dec!(500)));
        }
        _ => panic!("Expected SetBudget undo action"),
    }
}

#[test]
fn test_handle_action_clear_budget_no_undo_when_no_budget() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::ClearBudget("Food".to_string()))
        .unwrap();

    assert!(app.undo_stack.is_empty());
}

#[test]
fn test_handle_action_undo_budget_persists_to_db() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, db_path, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
        .unwrap();
    app.handle_action(Action::Undo).unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let count: i32 = conn
        .query_row(
            "SELECT COUNT(*) FROM budget_allowances WHERE category_name = ?1 AND month = ?2",
            params!["Food", "2025-01"],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn test_handle_action_apply_bulk_budget_creates_batch_undo() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Transport", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::ApplyBulkBudget(BulkBudgetOption::Net))
        .unwrap();

    assert_eq!(app.undo_stack.len(), 1);
    match &app.undo_stack[0] {
        UndoAction::Batch(actions) => {
            assert!(actions.len() >= 2);
            for action in actions {
                assert!(matches!(action, UndoAction::SetBudget { .. }));
            }
        }
        _ => panic!("Expected Batch undo action"),
    }
}

#[test]
fn test_handle_action_undo_reverses_bulk_budget() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Transport", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.view_mode = ViewMode::Budget;
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::ApplyBulkBudget(BulkBudgetOption::Net))
        .unwrap();
    let food_budget_after_bulk = app
        .budget_view
        .all_budgets
        .get("2025-01")
        .and_then(|m| m.get("Food"))
        .copied();
    assert!(food_budget_after_bulk.is_some());

    app.handle_action(Action::Undo).unwrap();

    let food_budget = app
        .budget_view
        .all_budgets
        .get("2025-01")
        .and_then(|m| m.get("Food"));
    assert!(food_budget.is_none());
}

#[test]
fn test_approve_category_transactions_sets_all_cleared() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
        create_test_transaction("3", "Bank", "2025-01-03", "Transport", dec!(-20)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
        for (i, item) in budget.items.iter().enumerate() {
            if let crate::components::budget::BudgetItem::Category(s) = item
                && s.category == "Food"
            {
                budget.table_state.select(Some(i));
                break;
            }
        }
    }

    assert!(!app.all_transactions[0].cleared);
    assert!(!app.all_transactions[1].cleared);
    assert!(!app.all_transactions[2].cleared);

    app.handle_action(Action::ApproveCategoryTransactions)
        .unwrap();

    assert!(app.all_transactions[0].cleared);
    assert!(app.all_transactions[1].cleared);
    assert!(!app.all_transactions[2].cleared);
}

#[test]
fn test_approve_category_transactions_creates_batch_undo() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
        for (i, item) in budget.items.iter().enumerate() {
            if let crate::components::budget::BudgetItem::Category(s) = item
                && s.category == "Food"
            {
                budget.table_state.select(Some(i));
                break;
            }
        }
    }

    app.handle_action(Action::ApproveCategoryTransactions)
        .unwrap();

    assert_eq!(app.undo_stack.len(), 1);
    match &app.undo_stack[0] {
        UndoAction::Batch(actions) => {
            assert_eq!(actions.len(), 2);
        }
        _ => panic!("Expected Batch undo action"),
    }
}

#[test]
fn test_approve_category_transactions_toggles_to_uncleared() {
    let mut tx1 = create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50));
    tx1.cleared = true;
    let mut tx2 = create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30));
    tx2.cleared = true;
    let transactions = vec![tx1, tx2];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
        for (i, item) in budget.items.iter().enumerate() {
            if let crate::components::budget::BudgetItem::Category(s) = item
                && s.category == "Food"
            {
                budget.table_state.select(Some(i));
                break;
            }
        }
    }

    assert!(app.all_transactions[0].cleared);
    assert!(app.all_transactions[1].cleared);

    app.handle_action(Action::ApproveCategoryTransactions)
        .unwrap();

    assert!(!app.all_transactions[0].cleared);
    assert!(!app.all_transactions[1].cleared);
    assert_eq!(app.undo_stack.len(), 1);
}

// Handler action tests
#[test]
fn test_handle_action_quit_returns_true() {
    let (mut app, _, _temp) = build_test_app(vec![], ViewMode::Transactions, Focus::Main);
    let result = app.handle_action(Action::Quit).unwrap();
    assert!(result);
}

#[test]
fn test_handle_action_noop_returns_false() {
    let (mut app, _, _temp) = build_test_app(vec![], ViewMode::Transactions, Focus::Main);
    let result = app.handle_action(Action::Noop).unwrap();
    assert!(!result);
}

#[test]
fn test_toggle_hide_cleared() {
    let (mut app, _, _temp) = build_test_app(vec![], ViewMode::Transactions, Focus::Main);
    assert!(!app.hide_cleared);
    app.handle_action(Action::ToggleHideCleared).unwrap();
    assert!(app.hide_cleared);
    app.handle_action(Action::ToggleHideCleared).unwrap();
    assert!(!app.hide_cleared);
}

#[test]
fn test_undo_stack_push_and_undo() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    // Push an undo action
    app.push_undo(UndoAction::SetCleared {
        transaction_id: "1".to_string(),
        old_cleared: false,
    });
    assert_eq!(app.undo_stack.len(), 1);
    assert!(app.redo_stack.is_empty());

    // Undo should move it to redo stack
    app.handle_action(Action::Undo).unwrap();
    assert!(app.undo_stack.is_empty());
    assert_eq!(app.redo_stack.len(), 1);
}

#[test]
fn test_redo_after_undo() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    app.push_undo(UndoAction::SetCleared {
        transaction_id: "1".to_string(),
        old_cleared: false,
    });
    app.handle_action(Action::Undo).unwrap();
    assert_eq!(app.redo_stack.len(), 1);

    app.handle_action(Action::Redo).unwrap();
    assert!(app.redo_stack.is_empty());
    assert_eq!(app.undo_stack.len(), 1);
}

#[test]
fn test_push_undo_clears_redo_stack() {
    let (mut app, _, _temp) = build_test_app(vec![], ViewMode::Transactions, Focus::Main);
    app.redo_stack.push(UndoAction::SetCleared {
        transaction_id: "old".to_string(),
        old_cleared: true,
    });

    app.push_undo(UndoAction::SetCleared {
        transaction_id: "new".to_string(),
        old_cleared: false,
    });

    assert!(app.redo_stack.is_empty());
}

#[test]
fn test_undo_empty_stack_does_nothing() {
    let (mut app, _, _temp) = build_test_app(vec![], ViewMode::Transactions, Focus::Main);
    assert!(app.undo_stack.is_empty());
    app.handle_action(Action::Undo).unwrap();
    assert!(app.undo_stack.is_empty());
    assert!(app.redo_stack.is_empty());
}

#[test]
fn test_redo_empty_stack_does_nothing() {
    let (mut app, _, _temp) = build_test_app(vec![], ViewMode::Transactions, Focus::Main);
    assert!(app.redo_stack.is_empty());
    app.handle_action(Action::Redo).unwrap();
    assert!(app.redo_stack.is_empty());
    assert!(app.undo_stack.is_empty());
}

#[test]
fn test_open_help_modal() {
    let (mut app, _, _temp) = build_test_app(vec![], ViewMode::Transactions, Focus::Main);
    assert!(matches!(app.active_modal, ActiveModal::None));
    app.handle_action(Action::OpenHelp).unwrap();
    assert!(matches!(app.active_modal, ActiveModal::ScrollableText(_)));
}

#[test]
fn test_open_budget_help_modal() {
    let (mut app, _, _temp) = build_test_app(vec![], ViewMode::Budget, Focus::Main);
    assert!(matches!(app.active_modal, ActiveModal::None));
    app.handle_action(Action::OpenBudgetHelp).unwrap();
    assert!(matches!(app.active_modal, ActiveModal::ScrollableText(_)));
}

#[test]
fn test_toggle_cleared_updates_transaction() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    assert!(!app.all_transactions[0].cleared);
    app.handle_action(Action::ToggleCleared).unwrap();
    assert!(app.all_transactions[0].cleared);
    assert_eq!(app.undo_stack.len(), 1);
}

#[test]
fn test_toggle_next_month_updates_transaction() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);
    app.transactions_view.select(0);

    assert!(!app.all_transactions[0].next_month);
    app.handle_action(Action::ToggleNextMonth).unwrap();
    assert!(app.all_transactions[0].next_month);
    assert_eq!(app.undo_stack.len(), 1);
}

#[test]
fn test_cycle_transaction_sort() {
    use crate::components::transactions::TransactionSortColumn;
    let (mut app, _, _temp) = build_test_app(vec![], ViewMode::Transactions, Focus::Main);
    app.handle_action(Action::CycleTransactionSort(TransactionSortColumn::Payee))
        .unwrap();
    // Column should change to the specified column
    assert_eq!(
        app.transactions_view.sort_column,
        TransactionSortColumn::Payee
    );
}

#[test]
fn test_open_bulk_budget_picker() {
    let (mut app, _, _temp) = build_test_app(vec![], ViewMode::Budget, Focus::Main);
    assert!(matches!(app.active_modal, ActiveModal::None));
    app.handle_action(Action::OpenBulkBudgetPicker).unwrap();
    assert!(matches!(app.active_modal, ActiveModal::BulkBudgetPicker(_)));
}

#[test]
fn test_apply_bulk_budget_last_month() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-02-01", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    // Set a budget for January
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
        budget.set_budget(
            "Food",
            dec!(200),
            &app.all_transactions,
            &app.archived_account_names,
        );
        budget
            .all_budgets
            .entry("2025-01".to_string())
            .or_default()
            .insert("Food".to_string(), dec!(200));
    }
    app.repo.save_budget("Food", "2025-01", dec!(200)).unwrap();

    // Move to February and apply bulk budget
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-02",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::ApplyBulkBudget(BulkBudgetOption::AssignedLastMonth))
        .unwrap();

    // Verify budget was applied
    {
        let budget = &app.budget_view;
        let feb_budget = budget
            .all_budgets
            .get("2025-02")
            .and_then(|m| m.get("Food"));
        assert_eq!(feb_budget, Some(&dec!(200)));
    }
}

#[test]
fn test_set_budget_creates_undo() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    app.handle_action(Action::SetBudget("Food".to_string(), dec!(100)))
        .unwrap();

    assert_eq!(app.undo_stack.len(), 1);
    match &app.undo_stack[0] {
        UndoAction::SetBudget {
            category, month, ..
        } => {
            assert_eq!(category, "Food");
            assert_eq!(month, "2025-01");
        }
        _ => panic!("Expected SetBudget undo action"),
    }
}

#[test]
fn test_clear_budget_only_creates_undo_if_existed() {
    let transactions = vec![create_test_transaction(
        "1",
        "Bank",
        "2025-01-01",
        "Food",
        dec!(-50),
    )];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2025-01",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    // Clear a budget that doesn't exist
    app.handle_action(Action::ClearBudget("Food".to_string()))
        .unwrap();
    assert!(app.undo_stack.is_empty());

    // Set a budget first
    app.handle_action(Action::SetBudget("Food".to_string(), dec!(100)))
        .unwrap();
    app.undo_stack.clear();

    // Now clear it - should create undo
    app.handle_action(Action::ClearBudget("Food".to_string()))
        .unwrap();
    assert_eq!(app.undo_stack.len(), 1);
}

#[test]
fn test_go_to_current_month_in_budget_view() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2024-06-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-01", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = build_test_app(transactions, ViewMode::Budget, Focus::Main);

    // Navigate to old month first
    {
        let budget = &mut app.budget_view;
        budget.go_to_month(
            "2024-06",
            &app.all_transactions,
            &app.archived_account_names,
        );
    }

    // Go to current month
    app.handle_action(Action::GoToCurrentMonth).unwrap();

    // Should be at current month now (depends on actual date, so just verify it changed)
    {
        let budget = &app.budget_view;
        assert_ne!(budget.selected_month(), "2024-06");
    }
}

#[test]
fn test_batch_undo_applies_all_actions() {
    let transactions = vec![
        create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
        create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
    ];
    let (mut app, _, _temp) = create_test_app_with_db(transactions);

    // Create a batch undo
    app.push_undo(UndoAction::Batch(vec![
        UndoAction::SetCleared {
            transaction_id: "1".to_string(),
            old_cleared: true,
        },
        UndoAction::SetCleared {
            transaction_id: "2".to_string(),
            old_cleared: true,
        },
    ]));

    // Set both transactions to cleared
    app.all_transactions[0].cleared = false;
    app.all_transactions[1].cleared = false;

    // Undo should restore both
    app.handle_action(Action::Undo).unwrap();
    assert!(app.all_transactions[0].cleared);
    assert!(app.all_transactions[1].cleared);
}
