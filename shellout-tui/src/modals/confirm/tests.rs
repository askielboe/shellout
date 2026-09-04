use super::*;
use crate::test_utils::key;

fn create_test_modal() -> ConfirmModal {
    ConfirmModal::new(
        "Delete".into(),
        "Are you sure?".into(),
        Action::DeleteSchedule,
    )
}

#[test]
fn test_escape_closes() {
    let mut modal = create_test_modal();
    let result = modal.handle_key(key(KeyCode::Esc));
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_n_closes() {
    let mut modal = create_test_modal();
    let result = modal.handle_key(key(KeyCode::Char('n')));
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_y_confirms() {
    let mut modal = create_test_modal();
    let result = modal.handle_key(key(KeyCode::Char('y')));
    assert!(matches!(
        result,
        ModalResult::Action(Action::DeleteSchedule)
    ));
}

#[test]
fn test_enter_confirms_when_yes_selected() {
    let mut modal = create_test_modal();
    modal.selected = 0;
    let result = modal.handle_key(key(KeyCode::Enter));
    assert!(matches!(
        result,
        ModalResult::Action(Action::DeleteSchedule)
    ));
}

#[test]
fn test_enter_closes_when_no_selected() {
    let mut modal = create_test_modal();
    modal.selected = 1;
    let result = modal.handle_key(key(KeyCode::Enter));
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_tab_switches_selection() {
    let mut modal = create_test_modal();
    assert_eq!(modal.selected, 1);

    modal.handle_key(key(KeyCode::Tab));
    assert_eq!(modal.selected, 0);

    modal.handle_key(key(KeyCode::Tab));
    assert_eq!(modal.selected, 1);
}

#[test]
fn test_left_right_navigation() {
    let mut modal = create_test_modal();
    modal.selected = 1;

    modal.handle_key(key(KeyCode::Left));
    assert_eq!(modal.selected, 0);

    modal.handle_key(key(KeyCode::Right));
    assert_eq!(modal.selected, 1);
}

#[test]
fn test_h_l_navigation() {
    let mut modal = create_test_modal();
    modal.selected = 1;

    modal.handle_key(key(KeyCode::Char('h')));
    assert_eq!(modal.selected, 0);

    modal.handle_key(key(KeyCode::Char('l')));
    assert_eq!(modal.selected, 1);
}

#[test]
fn test_uppercase_y_confirms() {
    let mut modal = create_test_modal();
    let result = modal.handle_key(key(KeyCode::Char('Y')));
    assert!(matches!(
        result,
        ModalResult::Action(Action::DeleteSchedule)
    ));
}

#[test]
fn test_uppercase_n_closes() {
    let mut modal = create_test_modal();
    let result = modal.handle_key(key(KeyCode::Char('N')));
    assert!(matches!(result, ModalResult::Close));
}
