use super::*;
use crate::modals::{Modal, ModalResult};
use crate::test_utils::{key, test_state};
use crossterm::event::KeyCode;

#[test]
fn test_enter_returns_reassign_action_when_first_selected() {
    let mut modal = new("Groceries".to_string());
    modal.set_selected(0);
    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::OpenCategoryPickerForReassign(cat)) if cat == "Groceries"
    ));
}

#[test]
fn test_enter_returns_unassign_action_when_second_selected() {
    let mut modal = new("Groceries".to_string());
    modal.set_selected(1);
    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::DeleteCategoryUnassign(cat)) if cat == "Groceries"
    ));
}
