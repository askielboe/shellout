use super::*;
use crate::modals::ModalResult;
use crate::test_utils::key;
use crossterm::event::KeyCode;

#[test]
fn test_navigation_and_escape() {
    let mut modal = new();

    assert_eq!(modal.selected(), 0);
    modal.handle_key(key(KeyCode::Char('k')));
    assert_eq!(modal.selected(), 0);
    modal.handle_key(key(KeyCode::Char('j')));
    assert_eq!(modal.selected(), 1);
    modal.handle_key(key(KeyCode::Up));
    assert_eq!(modal.selected(), 0);
    modal.handle_key(key(KeyCode::Down));
    assert_eq!(modal.selected(), 1);
    modal.set_selected(3);
    modal.handle_key(key(KeyCode::Char('j')));
    assert_eq!(modal.selected(), 3);
    assert!(matches!(
        modal.handle_key(key(KeyCode::Esc)),
        ModalResult::Close
    ));
}

#[test]
fn test_enter_returns_selected_action() {
    let mut modal = new();
    modal.set_selected(1);
    let result = modal.handle_key(key(KeyCode::Enter));
    assert!(matches!(
        result,
        ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AverageAssigned))
    ));
}

#[test]
fn test_number_keys_quick_select() {
    let mut modal = new();

    let result = modal.handle_key(key(KeyCode::Char('1')));
    assert!(matches!(
        result,
        ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AssignedLastMonth))
    ));

    let result = modal.handle_key(key(KeyCode::Char('2')));
    assert!(matches!(
        result,
        ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AverageAssigned))
    ));

    let result = modal.handle_key(key(KeyCode::Char('3')));
    assert!(matches!(
        result,
        ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::Needed))
    ));

    let result = modal.handle_key(key(KeyCode::Char('4')));
    assert!(matches!(
        result,
        ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::Net))
    ));
}

#[test]
fn test_out_of_range_number_ignored() {
    let mut modal = new();
    let result = modal.handle_key(key(KeyCode::Char('5')));
    assert!(matches!(result, ModalResult::Continue));

    let result = modal.handle_key(key(KeyCode::Char('0')));
    assert!(matches!(result, ModalResult::Continue));
}
