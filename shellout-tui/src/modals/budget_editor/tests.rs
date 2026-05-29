
use super::*;
use crate::test_utils::{key, test_state};
use rust_decimal_macros::dec;

#[test]
fn test_new_with_average() {
    let modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    assert_eq!(modal.category, "Food");
    // Avg12Mo, Manual, Clear
    assert_eq!(modal.options.len(), 3);
    assert_eq!(modal.selected, 0);
    assert!(matches!(modal.options[2], BudgetOption::Clear));
    assert_eq!(modal.current_budget, Decimal::ZERO);
}

#[test]
fn test_new_with_last_month() {
    let modal = BudgetEditorModal::new("Food".into(), None, Some(dec!(200)), dec!(100), None);
    // LastMonth, Avg12Mo, Manual, Clear
    assert_eq!(modal.options.len(), 4);
}

#[test]
fn test_new_with_needed() {
    let modal = BudgetEditorModal::new(
        "Food".into(),
        Some(dec!(50)),
        Some(dec!(200)),
        dec!(100),
        None,
    );
    // Needed, LastMonth, Avg12Mo, Manual, Clear
    assert_eq!(modal.options.len(), 5);
    assert!(matches!(modal.options[0], BudgetOption::Needed(_)));
    assert!(matches!(modal.options[4], BudgetOption::Clear));
}

#[test]
fn test_new_with_zero_needed_included() {
    let modal = BudgetEditorModal::new(
        "Food".into(),
        Some(dec!(0)),
        Some(dec!(200)),
        dec!(100),
        None,
    );
    // Needed, LastMonth, Avg12Mo, Manual, Clear
    assert_eq!(modal.options.len(), 5);
    assert!(matches!(modal.options[0], BudgetOption::Needed(_)));
    if let BudgetOption::Needed(v) = modal.options[0] {
        assert_eq!(v, dec!(0));
    }
}

#[test]
fn test_new_stores_current_budget() {
    let modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), Some(dec!(500)));
    assert_eq!(modal.current_budget, dec!(500));
}

#[test]
fn test_enter_applies_clear_option() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    modal.selected = 2;
    assert!(matches!(modal.options[2], BudgetOption::Clear));

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::ClearBudget(cat)) => {
            assert_eq!(cat, "Food");
        }
        _ => panic!("Expected ClearBudget action"),
    }
}

#[test]
fn test_escape_closes() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    let result = modal.handle_key(key(KeyCode::Esc), &test_state());
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_navigation_down() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    assert_eq!(modal.selected, 0);

    modal.handle_key(key(KeyCode::Down), &test_state());
    assert_eq!(modal.selected, 1);

    modal.handle_key(key(KeyCode::Char('j')), &test_state());
    assert_eq!(modal.selected, 2);
}

#[test]
fn test_navigation_up() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    modal.selected = 2;

    modal.handle_key(key(KeyCode::Up), &test_state());
    assert_eq!(modal.selected, 1);

    modal.handle_key(key(KeyCode::Char('k')), &test_state());
    assert_eq!(modal.selected, 0);
}

#[test]
fn test_navigation_boundaries() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);

    modal.handle_key(key(KeyCode::Up), &test_state());
    assert_eq!(modal.selected, 0);

    modal.selected = modal.options.len() - 1;
    modal.handle_key(key(KeyCode::Down), &test_state());
    assert_eq!(modal.selected, modal.options.len() - 1);
}

#[test]
fn test_enter_applies_selected_average() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    modal.selected = 0;

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::SetBudget(cat, amount)) => {
            assert_eq!(cat, "Food");
            assert_eq!(amount, dec!(100));
        }
        _ => panic!("Expected SetBudget action"),
    }
}

#[test]
fn test_typing_switches_to_manual() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    assert_eq!(modal.selected, 0);

    modal.handle_key(key(KeyCode::Char('5')), &test_state());
    assert_eq!(modal.selected, modal.options.len() - 2);
    assert_eq!(modal.manual_input, "5");
}

#[test]
fn test_manual_input_accumulates() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    modal.handle_key(key(KeyCode::Char('1')), &test_state());
    modal.handle_key(key(KeyCode::Char('2')), &test_state());
    modal.handle_key(key(KeyCode::Char('5')), &test_state());
    modal.handle_key(key(KeyCode::Char('.')), &test_state());
    modal.handle_key(key(KeyCode::Char('5')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());

    assert_eq!(modal.manual_input, "125.50");
}

#[test]
fn test_backspace_on_manual() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    modal.selected = modal.options.len() - 2;
    modal.manual_input = "123".into();

    modal.handle_key(key(KeyCode::Backspace), &test_state());
    assert_eq!(modal.manual_input, "12");
}

#[test]
fn test_enter_with_manual_input() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    modal.selected = modal.options.len() - 2;
    modal.manual_input = "200.50".into();

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::SetBudget(_, amount)) => {
            assert_eq!(amount, dec!(200.50));
        }
        _ => panic!("Expected SetBudget action"),
    }
}

#[test]
fn test_enter_with_empty_manual_continues() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    modal.selected = modal.options.len() - 2;

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(result, ModalResult::Continue));
}

#[test]
fn test_selected_value_returns_clear() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    modal.selected = 2;
    assert_eq!(modal.selected_value(), Some(Decimal::ZERO));
}

#[test]
fn test_is_manual_selected() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    assert!(!modal.is_manual_selected());

    modal.selected = modal.options.len() - 2;
    assert!(modal.is_manual_selected());
}

#[test]
fn test_minus_subtracts_from_current_budget() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), Some(dec!(500)));
    modal.handle_key(key(KeyCode::Char('-')), &test_state());
    modal.handle_key(key(KeyCode::Char('5')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());

    assert_eq!(modal.manual_input, "-50");

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::SetBudget(_, amount)) => {
            assert_eq!(amount, dec!(450));
        }
        _ => panic!("Expected SetBudget action"),
    }
}

#[test]
fn test_plus_adds_to_current_budget() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), Some(dec!(500)));
    modal.handle_key(key(KeyCode::Char('+')), &test_state());
    modal.handle_key(key(KeyCode::Char('1')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());

    assert_eq!(modal.manual_input, "+100");

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::SetBudget(_, amount)) => {
            assert_eq!(amount, dec!(600));
        }
        _ => panic!("Expected SetBudget action"),
    }
}

#[test]
fn test_minus_with_zero_current_budget() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    modal.handle_key(key(KeyCode::Char('-')), &test_state());
    modal.handle_key(key(KeyCode::Char('5')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::SetBudget(_, amount)) => {
            assert_eq!(amount, dec!(-50));
        }
        _ => panic!("Expected SetBudget action"),
    }
}

#[test]
fn test_plus_with_decimal() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), Some(dec!(200)));
    modal.handle_key(key(KeyCode::Char('+')), &test_state());
    modal.handle_key(key(KeyCode::Char('5')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());
    modal.handle_key(key(KeyCode::Char('.')), &test_state());
    modal.handle_key(key(KeyCode::Char('5')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());

    assert_eq!(modal.manual_input, "+50.50");

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::SetBudget(_, amount)) => {
            assert_eq!(amount, dec!(250.50));
        }
        _ => panic!("Expected SetBudget action"),
    }
}

#[test]
fn test_plain_number_overwrites() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), Some(dec!(500)));
    modal.handle_key(key(KeyCode::Char('3')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::SetBudget(_, amount)) => {
            assert_eq!(amount, dec!(300));
        }
        _ => panic!("Expected SetBudget action"),
    }
}

#[test]
fn test_invalid_manual_input_continues() {
    let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
    modal.selected = modal.options.len() - 2;
    modal.manual_input = "5-0".into();

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(result, ModalResult::Continue));
}
