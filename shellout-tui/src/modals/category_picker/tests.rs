
use super::*;
use crate::test_utils::{TestTransaction, key, test_state};
use rust_decimal_macros::dec;

fn tx(desc: &str, category: &str) -> Transaction {
    TestTransaction::new()
        .description(desc)
        .category(category)
        .account("Checking")
        .amount(dec!(-100))
        .build()
}

#[test]
fn test_new_with_categories() {
    let modal = CategoryPickerModal::new(vec!["Food".into(), "Transport".into()], None, &[]);
    assert_eq!(modal.filtered.len(), 2);
    assert_eq!(modal.list_state.selected(), Some(0));
}

#[test]
fn test_new_empty() {
    let modal = CategoryPickerModal::new(vec![], None, &[]);
    assert!(modal.filtered.is_empty());
    assert_eq!(modal.list_state.selected(), None);
}

#[test]
fn test_navigation_down() {
    let mut modal = CategoryPickerModal::new(vec!["A".into(), "B".into(), "C".into()], None, &[]);
    assert_eq!(modal.list_state.selected(), Some(0));

    modal.next();
    assert_eq!(modal.list_state.selected(), Some(1));

    modal.next();
    assert_eq!(modal.list_state.selected(), Some(2));

    modal.next();
    assert_eq!(modal.list_state.selected(), Some(2));
}

#[test]
fn test_navigation_up() {
    let mut modal = CategoryPickerModal::new(vec!["A".into(), "B".into(), "C".into()], None, &[]);
    modal.list_state.select(Some(2));

    modal.previous();
    assert_eq!(modal.list_state.selected(), Some(1));

    modal.previous();
    assert_eq!(modal.list_state.selected(), Some(0));

    modal.previous();
    assert_eq!(modal.list_state.selected(), Some(0));
}

#[test]
fn test_filter_updates_on_input() {
    let mut modal = CategoryPickerModal::new(
        vec!["Food".into(), "Transport".into(), "Fun".into()],
        None,
        &[],
    );
    modal.input.text = "Fo".into();
    modal.update_filter();

    assert_eq!(modal.filtered, vec!["Food"]);
}

#[test]
fn test_selected_returns_category() {
    let modal = CategoryPickerModal::new(vec!["Food".into(), "Transport".into()], None, &[]);
    assert_eq!(modal.selected(), Some("Food"));
}

#[test]
fn test_input_or_selected_uses_selected_when_available() {
    let modal = CategoryPickerModal::new(vec!["Food".into(), "Transport".into()], None, &[]);
    assert_eq!(modal.result_category(), "Food");
}

#[test]
fn test_input_or_selected_uses_input_when_no_matches() {
    let mut modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    modal.input.text = "NewCategory".into();
    modal.update_filter();

    assert_eq!(modal.result_category(), "NewCategory");
}

#[test]
fn test_escape_closes() {
    let mut modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    let result = modal.handle_key(key(KeyCode::Esc), &test_state());
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_enter_applies_category() {
    let mut modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    let result = modal.handle_key(key(KeyCode::Enter), &test_state());

    match result {
        ModalResult::Action(Action::ApplyCategory(cat)) => assert_eq!(cat, "Food"),
        _ => panic!("Expected ApplyCategory action"),
    }
}

#[test]
fn test_down_navigates() {
    let mut modal = CategoryPickerModal::new(vec!["A".into(), "B".into()], None, &[]);
    let result = modal.handle_key(key(KeyCode::Down), &test_state());

    assert!(matches!(result, ModalResult::Continue));
    assert_eq!(modal.list_state.selected(), Some(1));
}

#[test]
fn test_typing_filters() {
    let mut modal = CategoryPickerModal::new(
        vec!["Food".into(), "Fun".into(), "Transport".into()],
        None,
        &[],
    );
    modal.handle_key(key(KeyCode::Char('F')), &test_state());

    assert_eq!(modal.filtered.len(), 2);
}

#[test]
fn test_suggestion_shows_as_placeholder() {
    let current = tx("Netto", "");
    let history = vec![tx("Netto", "Groceries")];

    let modal = CategoryPickerModal::new(vec!["Groceries".into()], Some(&current), &history);

    assert_eq!(modal.placeholder(), Some("Groceries"));
}

#[test]
fn test_enter_accepts_suggestion() {
    let current = tx("Netto", "");
    let history = vec![tx("Netto", "Groceries")];

    let mut modal = CategoryPickerModal::new(vec!["Groceries".into()], Some(&current), &history);

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::ApplyCategory(cat)) => assert_eq!(cat, "Groceries"),
        _ => panic!("Expected ApplyCategory action"),
    }
}

#[test]
fn test_suggestion_ordered_first() {
    let current = tx("Netto", "");
    let history = vec![tx("Netto", "Groceries"), tx("Shell", "Transport")];

    let modal = CategoryPickerModal::new(
        vec!["Transport".into(), "Groceries".into(), "Other".into()],
        Some(&current),
        &history,
    );

    assert_eq!(modal.filtered[0], "Groceries");
}

#[test]
fn test_typing_clears_placeholder() {
    let current = tx("Netto", "");
    let history = vec![tx("Netto", "Groceries")];

    let mut modal = CategoryPickerModal::new(vec!["Groceries".into()], Some(&current), &history);

    modal.input.text = "T".into();
    assert_eq!(modal.placeholder(), None);
}

#[test]
fn test_search_reranks_suggestions() {
    let current = tx("Store", "");
    let history = vec![tx("Store", "Groceries"), tx("Gas", "Transport")];

    let mut modal = CategoryPickerModal::new(
        vec!["Groceries".into(), "Transport".into()],
        Some(&current),
        &history,
    );

    assert_eq!(modal.filtered[0], "Groceries");

    modal.input.text = "Tra".into();
    modal.update_filter();

    assert_eq!(modal.filtered[0], "Transport");
}

#[test]
fn test_bulk_mode_returns_bulk_action() {
    let mut modal = CategoryPickerModal::new_bulk(vec!["Food".into()], None, &[]);
    let result = modal.handle_key(key(KeyCode::Enter), &test_state());

    match result {
        ModalResult::Action(Action::ApplyCategoryBulk(cat)) => assert_eq!(cat, "Food"),
        _ => panic!("Expected ApplyCategoryBulk action"),
    }
}

#[test]
fn test_bulk_mode_flag_set() {
    let modal = CategoryPickerModal::new_bulk(vec!["Food".into()], None, &[]);
    assert!(modal.bulk);
}

#[test]
fn test_normal_mode_flag_not_set() {
    let modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    assert!(!modal.bulk);
}

#[test]
fn test_has_create_new_option_false_when_empty() {
    let modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    assert!(!modal.has_create_new_option());
}

#[test]
fn test_has_create_new_option_false_when_whitespace() {
    let mut modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    modal.input.text = "   ".into();
    assert!(!modal.has_create_new_option());
}

#[test]
fn test_has_create_new_option_true_when_text() {
    let mut modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    modal.input.text = "New".into();
    assert!(modal.has_create_new_option());
}

#[test]
fn test_navigate_to_create_new() {
    let mut modal = CategoryPickerModal::new(vec!["A".into(), "B".into()], None, &[]);
    modal.input.text = "A".into();
    modal.update_filter();

    assert_eq!(modal.list_state.selected(), Some(0));
    assert!(!modal.create_new_selected);

    modal.next();
    assert!(modal.create_new_selected);
    assert_eq!(modal.list_state.selected(), None);
}

#[test]
fn test_navigate_back_from_create_new() {
    let mut modal = CategoryPickerModal::new(vec!["A".into(), "B".into()], None, &[]);
    modal.input.text = "A".into();
    modal.update_filter();

    modal.next();
    assert!(modal.create_new_selected);

    modal.previous();
    assert!(!modal.create_new_selected);
    assert_eq!(modal.list_state.selected(), Some(0));
}

#[test]
fn test_create_new_selected_returns_input() {
    let mut modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    modal.input.text = "New Category".into();
    modal.update_filter();
    modal.create_new_selected = true;

    assert_eq!(modal.result_category(), "New Category");
}

#[test]
fn test_create_new_trims_whitespace() {
    let mut modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    modal.input.text = "  New Category  ".into();
    modal.create_new_selected = true;

    assert_eq!(modal.result_category(), "New Category");
}

#[test]
fn test_enter_creates_new_category() {
    let mut modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    modal.input.text = "New Category".into();
    modal.update_filter();

    modal.next();
    assert!(modal.create_new_selected);

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::ApplyCategory(cat)) => {
            assert_eq!(cat, "New Category")
        }
        _ => panic!("Expected ApplyCategory action"),
    }
}

#[test]
fn test_update_filter_resets_create_new() {
    let mut modal = CategoryPickerModal::new(vec!["A".into(), "B".into()], None, &[]);
    modal.input.text = "A".into();
    modal.update_filter();
    modal.create_new_selected = true;

    modal.input.text = "AB".into();
    modal.update_filter();

    assert!(!modal.create_new_selected);
}

#[test]
fn test_navigate_to_create_new_with_no_matches() {
    let mut modal = CategoryPickerModal::new(vec!["Food".into()], None, &[]);
    modal.input.text = "xyz".into();
    modal.update_filter();

    assert!(modal.filtered.is_empty());
    assert!(!modal.create_new_selected);

    modal.next();
    assert!(modal.create_new_selected);
}

#[test]
fn test_bulk_mode_create_new_returns_bulk_action() {
    let mut modal = CategoryPickerModal::new_bulk(vec!["Food".into()], None, &[]);
    modal.input.text = "New Category".into();
    modal.update_filter();
    modal.create_new_selected = true;

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::ApplyCategoryBulk(cat)) => {
            assert_eq!(cat, "New Category")
        }
        _ => panic!("Expected ApplyCategoryBulk action"),
    }
}

#[test]
fn test_current_category_set_from_transaction() {
    let current = tx("Netto", "Groceries");
    let modal = CategoryPickerModal::new(
        vec!["Groceries".into(), "Transport".into()],
        Some(&current),
        &[],
    );
    assert_eq!(modal.current_category.as_deref(), Some("Groceries"));
}

#[test]
fn test_current_category_uses_user_category() {
    let current = TestTransaction::new()
        .description("Netto")
        .category("original")
        .user_category("Custom")
        .account("Checking")
        .amount(dec!(-100))
        .build();
    let modal = CategoryPickerModal::new(
        vec!["Custom".into(), "original".into()],
        Some(&current),
        &[],
    );
    assert_eq!(modal.current_category.as_deref(), Some("Custom"));
}

#[test]
fn test_current_category_none_when_empty() {
    let current = tx("Netto", "");
    let modal = CategoryPickerModal::new(vec!["Groceries".into()], Some(&current), &[]);
    assert_eq!(modal.current_category, None);
}

#[test]
fn test_current_category_none_when_no_transaction() {
    let modal = CategoryPickerModal::new(vec!["Groceries".into()], None, &[]);
    assert_eq!(modal.current_category, None);
}

#[test]
fn test_reassign_mode_create_new_returns_reassign_action() {
    let mut modal = CategoryPickerModal::new_for_reassign(vec!["Food".into()], "Old".into());
    modal.input.text = "New Category".into();
    modal.update_filter();
    modal.create_new_selected = true;

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    match result {
        ModalResult::Action(Action::DeleteCategoryReassign(old, new)) => {
            assert_eq!(old, "Old");
            assert_eq!(new, "New Category");
        }
        _ => panic!("Expected DeleteCategoryReassign action"),
    }
}
