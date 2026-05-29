
use super::*;

fn make_snapshot(view_mode: ViewMode, selected: Option<usize>) -> NavigationSnapshot {
    NavigationSnapshot {
        view_mode,
        transaction_selected: selected,
        ..Default::default()
    }
}

#[test]
fn test_empty_history_returns_none() {
    let mut history = NavigationHistory::new(50);
    let current = make_snapshot(ViewMode::Transactions, Some(0));
    assert!(history.back(current.clone()).is_none());
    assert!(history.forward(current).is_none());
}

#[test]
fn test_push_then_back() {
    let mut history = NavigationHistory::new(50);
    let snap1 = make_snapshot(ViewMode::Transactions, Some(0));
    let snap2 = make_snapshot(ViewMode::Budget, Some(5));

    history.push(snap1.clone());
    let result = history.back(snap2.clone());

    assert_eq!(result, Some(snap1));
    assert!(!history.forward_stack.is_empty());
}

#[test]
fn test_back_then_forward() {
    let mut history = NavigationHistory::new(50);
    let snap1 = make_snapshot(ViewMode::Transactions, Some(0));
    let snap2 = make_snapshot(ViewMode::Budget, Some(5));

    history.push(snap1.clone());
    history.back(snap2.clone());
    let result = history.forward(snap1.clone());

    assert_eq!(result, Some(snap2));
}

#[test]
fn test_new_navigation_clears_forward_stack() {
    let mut history = NavigationHistory::new(50);
    let snap1 = make_snapshot(ViewMode::Transactions, Some(0));
    let snap2 = make_snapshot(ViewMode::Budget, Some(5));
    let snap3 = make_snapshot(ViewMode::Schedule, Some(10));

    history.push(snap1.clone());
    history.back(snap2.clone());
    assert!(!history.forward_stack.is_empty());

    history.push(snap3);
    assert!(history.forward_stack.is_empty());
}

#[test]
fn test_capacity_limit() {
    let mut history = NavigationHistory::new(3);
    let snap1 = make_snapshot(ViewMode::Transactions, Some(0));
    let snap2 = make_snapshot(ViewMode::Transactions, Some(1));
    let snap3 = make_snapshot(ViewMode::Transactions, Some(2));
    let snap4 = make_snapshot(ViewMode::Transactions, Some(3));

    history.push(snap1);
    history.push(snap2);
    history.push(snap3);
    history.push(snap4.clone());

    assert_eq!(history.back_stack.len(), 3);

    let current = make_snapshot(ViewMode::Transactions, Some(4));
    let first = history.back(current).unwrap();
    assert_eq!(first.transaction_selected, Some(3));
}

#[test]
fn test_duplicate_push_ignored() {
    let mut history = NavigationHistory::new(50);
    let snap = make_snapshot(ViewMode::Transactions, Some(0));

    history.push(snap.clone());
    history.push(snap.clone());
    history.push(snap.clone());

    assert_eq!(history.back_stack.len(), 1);
}

#[test]
fn test_multiple_back_forward() {
    let mut history = NavigationHistory::new(50);
    let snap1 = make_snapshot(ViewMode::Transactions, Some(1));
    let snap2 = make_snapshot(ViewMode::Transactions, Some(2));
    let snap3 = make_snapshot(ViewMode::Transactions, Some(3));

    history.push(snap1.clone());
    history.push(snap2.clone());

    let current = snap3.clone();
    let prev = history.back(current).unwrap();
    assert_eq!(prev.transaction_selected, Some(2));

    let prev2 = history.back(snap2.clone()).unwrap();
    assert_eq!(prev2.transaction_selected, Some(1));

    let next = history.forward(snap1.clone()).unwrap();
    assert_eq!(next.transaction_selected, Some(2));

    let next2 = history.forward(snap2.clone()).unwrap();
    assert_eq!(next2.transaction_selected, Some(3));

    assert!(history.forward_stack.is_empty());
}

#[test]
fn test_default_snapshot() {
    let snap = NavigationSnapshot::default();
    assert_eq!(snap.view_mode, ViewMode::Budget);
    assert_eq!(snap.focus, Focus::Main);
    assert!(!snap.category_panel_open);
    assert!(snap.selected_account.is_none());
    assert!(snap.transaction_selected.is_none());
}

#[test]
fn test_snapshot_equality() {
    let snap1 = NavigationSnapshot::default();
    let snap2 = NavigationSnapshot::default();
    assert_eq!(snap1, snap2);

    let snap3 = NavigationSnapshot {
        view_mode: ViewMode::Transactions,
        ..Default::default()
    };
    assert_ne!(snap1, snap3);
}
