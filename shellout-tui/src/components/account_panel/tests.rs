use super::*;
use rust_decimal_macros::dec;

fn make_account(name: &str) -> Account {
    Account {
        name: name.to_string(),
        balance: dec!(100),
        currency: "DKK".to_string(),
    }
}

#[test]
fn test_new_empty() {
    let panel = AccountPanel::new(vec![], vec![], vec![]);
    assert!(panel.active_accounts.is_empty());
    assert!(panel.archived_accounts.is_empty());
    assert_eq!(panel.list_state.selected(), Some(0));
}

#[test]
fn test_new_with_accounts() {
    let accounts = vec![make_account("Checking"), make_account("Savings")];
    let panel = AccountPanel::new(accounts, vec![], vec![]);

    assert_eq!(panel.active_accounts.len(), 2);
    assert!(panel.archived_accounts.is_empty());
}

#[test]
fn test_new_with_archived() {
    let accounts = vec![make_account("Checking"), make_account("Old Account")];
    let archived = vec!["Old Account".to_string()];
    let panel = AccountPanel::new(accounts, archived, vec![]);

    assert_eq!(panel.active_accounts.len(), 1);
    assert_eq!(panel.archived_accounts.len(), 1);
    assert_eq!(panel.archived_accounts[0].name, "Old Account");
}

#[test]
fn test_new_respects_order() {
    let accounts = vec![
        make_account("Checking"),
        make_account("Savings"),
        make_account("Credit"),
    ];
    let order = vec![
        "Credit".to_string(),
        "Savings".to_string(),
        "Checking".to_string(),
    ];
    let panel = AccountPanel::new(accounts, vec![], order);

    assert_eq!(panel.active_accounts[0].name, "Credit");
    assert_eq!(panel.active_accounts[1].name, "Savings");
    assert_eq!(panel.active_accounts[2].name, "Checking");
}

#[test]
fn test_navigation_skips_separators() {
    let accounts = vec![make_account("Checking")];
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    assert_eq!(panel.list_state.selected(), Some(0));
    panel.next();
    assert_eq!(panel.list_state.selected(), Some(1));
    panel.next();
    assert_eq!(panel.list_state.selected(), Some(2));
    panel.next();
    assert_eq!(panel.list_state.selected(), Some(3));
    panel.next();
    assert_eq!(panel.list_state.selected(), Some(5));
}

#[test]
fn test_mouse_scroll_skips_separator_at_viewport_start() {
    let accounts = (0..20)
        .map(|i| make_account(&format!("Account {i}")))
        .collect();
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    panel.handle_mouse_scroll(4);

    assert_eq!(panel.list_state.offset(), 4);
    assert_eq!(panel.list_state.selected(), Some(5));
}

#[test]
fn test_selected_account() {
    let accounts = vec![make_account("Checking"), make_account("Savings")];
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    assert_eq!(panel.selected_account(), None);
    panel.next();
    panel.next();
    panel.next();
    panel.next();
    assert_eq!(panel.selected_account(), Some("Checking"));

    panel.next();
    assert_eq!(panel.selected_account(), Some("Savings"));
}

#[test]
fn test_select_account_by_name() {
    let accounts = vec![make_account("Checking"), make_account("Savings")];
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    assert!(panel.select_account_by_name("Savings"));
    assert_eq!(panel.selected_account(), Some("Savings"));

    assert!(panel.select_account_by_name("Checking"));
    assert_eq!(panel.selected_account(), Some("Checking"));

    assert!(!panel.select_account_by_name("NonExistent"));
    assert_eq!(panel.selected_account(), Some("Checking"));
}

#[test]
fn test_select_account_by_name_archived() {
    let accounts = vec![make_account("Active"), make_account("Archived")];
    let mut panel = AccountPanel::new(accounts, vec!["Archived".to_string()], vec![]);

    panel.toggle_archived_fold();

    assert!(panel.select_account_by_name("Archived"));
    assert_eq!(panel.selected_account(), Some("Archived"));
}

#[test]
fn test_is_budget_selected() {
    let accounts = vec![make_account("Checking")];
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    assert!(panel.is_budget_selected());
    panel.next();
    assert!(!panel.is_budget_selected());
}

#[test]
fn test_is_schedule_selected() {
    let accounts = vec![make_account("Checking")];
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    panel.next();
    panel.next();
    assert!(panel.is_schedule_selected());
}

#[test]
fn test_is_archived_header_selected() {
    let accounts = vec![make_account("Active"), make_account("Archived")];
    let mut panel = AccountPanel::new(accounts, vec!["Archived".to_string()], vec![]);

    assert!(!panel.is_archived_header_selected());

    while !panel.is_archived_header_selected() {
        panel.next();
    }
    assert!(panel.is_archived_header_selected());
}

#[test]
fn test_toggle_archived_fold() {
    let accounts = vec![make_account("Active"), make_account("Archived")];
    let mut panel = AccountPanel::new(accounts, vec!["Archived".to_string()], vec![]);

    assert!(panel.archived_folded);
    assert!(
        !panel
            .rows
            .iter()
            .any(|r| matches!(r, AccountRow::Archived(_)))
    );

    panel.toggle_archived_fold();

    assert!(!panel.archived_folded);
    assert!(
        panel
            .rows
            .iter()
            .any(|r| matches!(r, AccountRow::Archived(_)))
    );

    panel.toggle_archived_fold();

    assert!(panel.archived_folded);
    assert!(
        !panel
            .rows
            .iter()
            .any(|r| matches!(r, AccountRow::Archived(_)))
    );
}

#[test]
fn test_select_view() {
    let accounts = vec![make_account("Checking")];
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    panel.select_view(ViewSelection::Budget);
    assert!(panel.is_budget_selected());

    panel.select_view(ViewSelection::Schedule);
    assert!(panel.is_schedule_selected());

    panel.select_view(ViewSelection::Settings);
    assert!(panel.is_settings_selected());

    panel.select_view(ViewSelection::Transactions);
    assert!(!panel.is_budget_selected());
    assert!(!panel.is_schedule_selected());
    assert!(!panel.is_settings_selected());
    assert!(matches!(
        panel.selected_row(),
        Some(AccountRow::Transactions)
    ));
}

#[test]
fn test_archive_selected() {
    let accounts = vec![make_account("Checking"), make_account("Savings")];
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    panel.next();
    panel.next();
    panel.next();
    panel.next();
    assert_eq!(panel.selected_account(), Some("Checking"));

    panel.archive_selected();
    assert_eq!(panel.active_accounts.len(), 1);
    assert_eq!(panel.archived_accounts.len(), 1);
    assert_eq!(panel.archived_accounts[0].name, "Checking");
}

#[test]
fn test_unarchive_selected() {
    let accounts = vec![make_account("Checking"), make_account("Old")];
    let archived = vec!["Old".to_string()];
    let mut panel = AccountPanel::new(accounts, archived, vec![]);

    panel.toggle_archived_fold();

    let archived_idx = panel
        .rows
        .iter()
        .position(|r| matches!(r, AccountRow::Archived(0)))
        .unwrap();
    panel.list_state.select(Some(archived_idx));

    panel.unarchive_selected();
    assert_eq!(panel.active_accounts.len(), 2);
    assert!(panel.archived_accounts.is_empty());
}

#[test]
fn test_move_down() {
    let accounts = vec![make_account("A"), make_account("B"), make_account("C")];
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    panel.next();
    panel.next();
    panel.next();
    panel.next();
    assert_eq!(panel.selected_account(), Some("A"));

    let moved = panel.move_down();
    assert!(moved);
    assert_eq!(panel.active_accounts[0].name, "B");
    assert_eq!(panel.active_accounts[1].name, "A");
}

#[test]
fn test_move_up() {
    let accounts = vec![make_account("A"), make_account("B"), make_account("C")];
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    panel.next();
    panel.next();
    panel.next();
    panel.next();
    panel.next();
    assert_eq!(panel.selected_account(), Some("B"));

    let moved = panel.move_up();
    assert!(moved);
    assert_eq!(panel.active_accounts[0].name, "B");
    assert_eq!(panel.active_accounts[1].name, "A");
}

#[test]
fn test_get_order() {
    let accounts = vec![make_account("Checking"), make_account("Savings")];
    let panel = AccountPanel::new(accounts, vec![], vec![]);

    let order = panel.get_order();
    assert_eq!(order, vec!["Checking", "Savings"]);
}

#[test]
fn test_move_at_boundary() {
    let accounts = vec![make_account("A"), make_account("B")];
    let mut panel = AccountPanel::new(accounts, vec![], vec![]);

    panel.next();
    panel.next();
    panel.next();
    panel.next();
    assert_eq!(panel.selected_account(), Some("A"));

    let moved = panel.move_up();
    assert!(!moved);

    panel.next();
    assert_eq!(panel.selected_account(), Some("B"));
    let moved = panel.move_down();
    assert!(!moved);
}
