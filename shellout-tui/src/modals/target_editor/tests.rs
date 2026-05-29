
use super::*;
use crate::test_utils::{key, test_state};
use rust_decimal_macros::dec;

#[test]
fn test_new_empty() {
    let modal = TargetEditorModal::new("Food".into(), None, None, None);
    assert_eq!(modal.category, "Food");
    assert_eq!(modal.amount_input, "");
    assert_eq!(modal.date_input, "");
    assert!(modal.recurrence.is_none());
}

#[test]
fn test_new_with_existing() {
    let modal = TargetEditorModal::new("Food".into(), Some(dec!(1200)), Some("2025-12"), None);
    assert_eq!(modal.amount_input, "1200.00");
    assert_eq!(modal.date_input, "2025-12");
}

#[test]
fn test_new_with_recurrence() {
    let modal = TargetEditorModal::new(
        "Food".into(),
        Some(dec!(100)),
        None,
        Some(Recurrence::Monthly(1)),
    );
    assert_eq!(modal.amount_input, "100.00");
    assert_eq!(modal.date_input, "");
    assert!(matches!(modal.recurrence, Some(Recurrence::Monthly(_))));
}

#[test]
fn test_escape_closes() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    let result = modal.handle_key(key(KeyCode::Esc), &test_state());
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_tab_switches_field() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    assert_eq!(modal.field, Field::Amount);

    modal.handle_key(key(KeyCode::Tab), &test_state());
    assert_eq!(modal.field, Field::Date);

    modal.handle_key(key(KeyCode::Tab), &test_state());
    assert_eq!(modal.field, Field::Recurrence);

    modal.handle_key(key(KeyCode::Tab), &test_state());
    assert_eq!(modal.field, Field::Amount);
}

#[test]
fn test_backtab_switches_field() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.handle_key(key(KeyCode::BackTab), &test_state());
    assert_eq!(modal.field, Field::Recurrence);
}

#[test]
fn test_typing_amount() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.handle_key(key(KeyCode::Char('1')), &test_state());
    modal.handle_key(key(KeyCode::Char('2')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());
    assert_eq!(modal.amount_input, "1200");
}

#[test]
fn test_typing_date() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.handle_key(key(KeyCode::Tab), &test_state());
    modal.handle_key(key(KeyCode::Char('2')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());
    modal.handle_key(key(KeyCode::Char('2')), &test_state());
    modal.handle_key(key(KeyCode::Char('5')), &test_state());
    modal.handle_key(key(KeyCode::Char('-')), &test_state());
    modal.handle_key(key(KeyCode::Char('1')), &test_state());
    modal.handle_key(key(KeyCode::Char('2')), &test_state());
    assert_eq!(modal.date_input, "2025-12");
}

#[test]
fn test_backspace() {
    let mut modal = TargetEditorModal::new("Food".into(), Some(dec!(1200)), None, None);
    modal.handle_key(key(KeyCode::Backspace), &test_state());
    assert_eq!(modal.amount_input, "1200.0");
}

#[test]
fn test_enter_saves_onetime_target() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.amount_input = "1200".into();
    modal.date_input = "2025-12".into();

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::SetTarget(cat, amount, date, recurrence)) => {
            assert_eq!(cat, "Food");
            assert_eq!(amount, dec!(1200));
            assert_eq!(date, "2025-12");
            assert!(recurrence.is_none());
        }
        _ => panic!("Expected SetTarget action"),
    }
}

#[test]
fn test_enter_saves_recurring_target_without_date() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, Some(Recurrence::Monthly(1)));
    modal.amount_input = "100".into();
    modal.date_input = "".into();

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::SetTarget(cat, amount, date, recurrence)) => {
            assert_eq!(cat, "Food");
            assert_eq!(amount, dec!(100));
            assert_eq!(date, "");
            assert!(matches!(recurrence, Some(Recurrence::Monthly(_))));
        }
        _ => panic!("Expected SetTarget action"),
    }
}

#[test]
fn test_enter_saves_recurring_target_with_end_date() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, Some(Recurrence::Yearly));
    modal.amount_input = "1200".into();
    modal.date_input = "2030-01".into();

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::SetTarget(cat, amount, date, recurrence)) => {
            assert_eq!(cat, "Food");
            assert_eq!(amount, dec!(1200));
            assert_eq!(date, "2030-01");
            assert_eq!(recurrence, Some(Recurrence::Yearly));
        }
        _ => panic!("Expected SetTarget action"),
    }
}

#[test]
fn test_enter_with_empty_amount_deletes() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::DeleteTarget(cat)) => {
            assert_eq!(cat, "Food");
        }
        _ => panic!("Expected DeleteTarget action"),
    }
}

#[test]
fn test_enter_with_zero_amount_deletes() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.amount_input = "0".into();
    modal.date_input = "2025-12".into();

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::DeleteTarget(_))
    ));
}

#[test]
fn test_enter_continues_without_date_for_onetime() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.amount_input = "1200".into();

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(result, ModalResult::Continue));
}

#[test]
fn test_rejects_invalid_chars() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.handle_key(key(KeyCode::Char('a')), &test_state());
    assert_eq!(modal.amount_input, "");

    modal.handle_key(key(KeyCode::Tab), &test_state());
    modal.handle_key(key(KeyCode::Char('a')), &test_state());
    assert_eq!(modal.date_input, "");
}

#[test]
fn test_enter_rejects_invalid_month() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.amount_input = "1200".into();
    modal.date_input = "2025-99".into(); // invalid month

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(result, ModalResult::Continue));
}

#[test]
fn test_enter_rejects_short_date() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.amount_input = "1200".into();
    modal.date_input = "2025".into(); // too short

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(result, ModalResult::Continue));
}

#[test]
fn test_cycle_recurrence_forward() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.field = Field::Recurrence;

    assert!(modal.recurrence.is_none());
    modal.handle_key(key(KeyCode::Down), &test_state());
    assert!(matches!(modal.recurrence, Some(Recurrence::Monthly(_))));
    modal.handle_key(key(KeyCode::Down), &test_state());
    assert_eq!(modal.recurrence, Some(Recurrence::Bimonthly));
    modal.handle_key(key(KeyCode::Down), &test_state());
    assert_eq!(modal.recurrence, Some(Recurrence::Quarterly));
    modal.handle_key(key(KeyCode::Down), &test_state());
    assert_eq!(modal.recurrence, Some(Recurrence::Semiannual));
    modal.handle_key(key(KeyCode::Down), &test_state());
    assert_eq!(modal.recurrence, Some(Recurrence::Yearly));
    modal.handle_key(key(KeyCode::Down), &test_state());
    assert!(modal.recurrence.is_none()); // wraps around
}

#[test]
fn test_cycle_recurrence_backward() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.field = Field::Recurrence;

    assert!(modal.recurrence.is_none());
    modal.handle_key(key(KeyCode::Up), &test_state());
    assert_eq!(modal.recurrence, Some(Recurrence::Yearly));
    modal.handle_key(key(KeyCode::Up), &test_state());
    assert_eq!(modal.recurrence, Some(Recurrence::Semiannual));
}

#[test]
fn test_j_k_navigation_in_recurrence() {
    let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
    modal.field = Field::Recurrence;

    modal.handle_key(key(KeyCode::Char('j')), &test_state());
    assert!(matches!(modal.recurrence, Some(Recurrence::Monthly(_))));
    modal.handle_key(key(KeyCode::Char('k')), &test_state());
    assert!(modal.recurrence.is_none());
}
