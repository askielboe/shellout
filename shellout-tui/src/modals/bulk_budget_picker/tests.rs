use super::*;
use crate::modals::{Modal, ModalResult};
use crate::test_utils::{key, test_state};
use crossterm::event::KeyCode;

#[test]
fn test_navigation_and_escape() {
    let mut modal = new();

    assert_eq!(modal.selected(), 0);
    modal.handle_key(key(KeyCode::Char('k')), &test_state());
    assert_eq!(modal.selected(), 0);
    modal.handle_key(key(KeyCode::Char('j')), &test_state());
    assert_eq!(modal.selected(), 1);
    modal.handle_key(key(KeyCode::Up), &test_state());
    assert_eq!(modal.selected(), 0);
    modal.handle_key(key(KeyCode::Down), &test_state());
    assert_eq!(modal.selected(), 1);
    modal.set_selected(3);
    modal.handle_key(key(KeyCode::Char('j')), &test_state());
    assert_eq!(modal.selected(), 3);
    assert!(matches!(
        modal.handle_key(key(KeyCode::Esc), &test_state()),
        ModalResult::Close
    ));
}

#[test]
fn test_enter_returns_selected_action() {
    let mut modal = new();
    modal.set_selected(1);
    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AverageAssigned))
    ));
}

#[test]
fn test_number_keys_quick_select() {
    let mut modal = new();

    let result = modal.handle_key(key(KeyCode::Char('1')), &test_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AssignedLastMonth))
    ));

    let result = modal.handle_key(key(KeyCode::Char('2')), &test_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AverageAssigned))
    ));

    let result = modal.handle_key(key(KeyCode::Char('3')), &test_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::Needed))
    ));

    let result = modal.handle_key(key(KeyCode::Char('4')), &test_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::Net))
    ));
}

#[test]
fn test_out_of_range_number_ignored() {
    let mut modal = new();
    let result = modal.handle_key(key(KeyCode::Char('5')), &test_state());
    assert!(matches!(result, ModalResult::Continue));

    let result = modal.handle_key(key(KeyCode::Char('0')), &test_state());
    assert!(matches!(result, ModalResult::Continue));
}
