
use super::*;
use crate::test_utils::{TestTransaction, key, test_state};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn tx(id: &str, desc: &str, amount: Decimal) -> Transaction {
    TestTransaction::new()
        .id(id)
        .description(desc)
        .amount(amount)
        .build()
}

#[test]
fn test_new_with_candidates() {
    let candidates = vec![tx("1", "Test 1", dec!(-100)), tx("2", "Test 2", dec!(-200))];
    let modal = TransactionMatcherModal::new("sched_1".into(), candidates);

    assert_eq!(modal.schedule_id, "sched_1");
    assert_eq!(modal.candidates.len(), 2);
    assert_eq!(modal.list_state.selected(), Some(0));
}

#[test]
fn test_new_empty() {
    let modal = TransactionMatcherModal::new("sched_1".into(), vec![]);
    assert!(modal.candidates.is_empty());
    assert_eq!(modal.list_state.selected(), None);
}

#[test]
fn test_escape_closes() {
    let mut modal = TransactionMatcherModal::new("sched_1".into(), vec![]);
    let result = modal.handle_key(key(KeyCode::Esc), &test_state());
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_navigation_down() {
    let candidates = vec![
        tx("1", "Test 1", dec!(-100)),
        tx("2", "Test 2", dec!(-200)),
        tx("3", "Test 3", dec!(-300)),
    ];
    let mut modal = TransactionMatcherModal::new("sched_1".into(), candidates);

    modal.handle_key(key(KeyCode::Down), &test_state());
    assert_eq!(modal.list_state.selected(), Some(1));

    modal.handle_key(key(KeyCode::Char('j')), &test_state());
    assert_eq!(modal.list_state.selected(), Some(2));

    modal.handle_key(key(KeyCode::Down), &test_state());
    assert_eq!(modal.list_state.selected(), Some(2));
}

#[test]
fn test_navigation_up() {
    let candidates = vec![tx("1", "Test 1", dec!(-100)), tx("2", "Test 2", dec!(-200))];
    let mut modal = TransactionMatcherModal::new("sched_1".into(), candidates);
    modal.list_state.select(Some(1));

    modal.handle_key(key(KeyCode::Up), &test_state());
    assert_eq!(modal.list_state.selected(), Some(0));

    modal.handle_key(key(KeyCode::Char('k')), &test_state());
    assert_eq!(modal.list_state.selected(), Some(0));
}

#[test]
fn test_enter_matches_transaction() {
    let candidates = vec![tx("tx_123", "Test", dec!(-100))];
    let mut modal = TransactionMatcherModal::new("sched_456".into(), candidates);

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::MatchTransaction(sched_id, tx_id)) => {
            assert_eq!(sched_id, "sched_456");
            assert_eq!(tx_id, "tx_123");
        }
        _ => panic!("Expected MatchTransaction action"),
    }
}

#[test]
fn test_enter_with_no_candidates() {
    let mut modal = TransactionMatcherModal::new("sched_1".into(), vec![]);
    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(result, ModalResult::Continue));
}

#[test]
fn test_enter_with_no_selection() {
    let candidates = vec![tx("1", "Test", dec!(-100))];
    let mut modal = TransactionMatcherModal::new("sched_1".into(), candidates);
    modal.list_state.select(None);

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(result, ModalResult::Continue));
}
