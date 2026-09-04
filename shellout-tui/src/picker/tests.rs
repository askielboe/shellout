use super::*;

#[test]
fn test_category_picker_initialization() {
    let categories = vec!["Food".into(), "Transport".into(), "Shopping".into()];
    let picker = CategoryPicker::new(categories.clone());

    assert_eq!(picker.filtered, categories);
    assert_eq!(picker.list_state.selected(), Some(0));
}

#[test]
fn test_category_picker_empty_initialization() {
    let picker = CategoryPicker::new(vec![]);

    assert!(picker.filtered.is_empty());
    assert_eq!(picker.list_state.selected(), None);
}

#[test]
fn test_category_picker_filter_by_prefix() {
    let categories = vec!["Food".into(), "Transport".into(), "Shopping".into()];
    let mut picker = CategoryPicker::new(categories);

    picker.input.text = "fo".into();
    picker.update_filter();

    assert_eq!(picker.filtered, vec!["Food"]);
    assert_eq!(picker.list_state.selected(), Some(0));
}

#[test]
fn test_category_picker_filter_by_fuzzy() {
    let categories = vec!["Food".into(), "Transport".into(), "Shopping".into()];
    let mut picker = CategoryPicker::new(categories);

    picker.input.text = "trp".into();
    picker.update_filter();

    assert_eq!(picker.filtered, vec!["Transport"]);
}

#[test]
fn test_category_picker_no_matches() {
    let categories = vec!["Food".into(), "Transport".into()];
    let mut picker = CategoryPicker::new(categories);

    picker.input.text = "xyz".into();
    picker.update_filter();

    assert!(picker.filtered.is_empty());
    assert_eq!(picker.list_state.selected(), None);
}

#[test]
fn test_category_picker_sorting() {
    let categories = vec!["Foobar".into(), "Food".into(), "Transport".into()];
    let mut picker = CategoryPicker::new(categories);

    picker.input.text = "fo".into();
    picker.update_filter();

    assert_eq!(picker.filtered.len(), 2);
    assert!(picker.filtered.contains(&"Food".to_string()));
    assert!(picker.filtered.contains(&"Foobar".to_string()));
    assert!(!picker.filtered.contains(&"Transport".to_string()));
}

#[test]
fn test_category_picker_navigation() {
    let categories = vec!["A".into(), "B".into(), "C".into()];
    let mut picker = CategoryPicker::new(categories);

    assert_eq!(picker.list_state.selected(), Some(0));

    picker.next();
    assert_eq!(picker.list_state.selected(), Some(1));

    picker.next();
    assert_eq!(picker.list_state.selected(), Some(2));

    picker.next();
    assert_eq!(picker.list_state.selected(), Some(2));

    picker.previous();
    assert_eq!(picker.list_state.selected(), Some(1));

    picker.previous();
    assert_eq!(picker.list_state.selected(), Some(0));

    picker.previous();
    assert_eq!(picker.list_state.selected(), Some(0));
}

#[test]
fn test_category_picker_input_or_selected_prefers_selected() {
    let categories = vec!["Food".into(), "Transport".into()];
    let mut picker = CategoryPicker::new(categories);

    picker.input.text = "fo".into();
    picker.update_filter();

    assert_eq!(picker.input_or_selected(), "Food");
}

#[test]
fn test_category_picker_input_or_selected_uses_input_when_no_match() {
    let categories = vec!["Food".into(), "Transport".into()];
    let mut picker = CategoryPicker::new(categories);

    picker.input.text = "Custom Category".into();
    picker.update_filter();

    assert_eq!(picker.input_or_selected(), "Custom Category");
}

#[test]
fn test_account_picker_initialization() {
    let accounts = vec!["Checking".into(), "Savings".into(), "Credit".into()];
    let picker = StringPicker::new(accounts.clone());

    assert_eq!(picker.filtered, accounts);
    assert_eq!(picker.list_state.selected(), Some(0));
}

#[test]
fn test_account_picker_empty_initialization() {
    let picker = StringPicker::new(vec![]);

    assert!(picker.filtered.is_empty());
    assert_eq!(picker.list_state.selected(), None);
}

#[test]
fn test_account_picker_navigation() {
    let accounts = vec!["A".into(), "B".into(), "C".into()];
    let mut picker = StringPicker::new(accounts);

    assert_eq!(picker.list_state.selected(), Some(0));

    picker.next();
    assert_eq!(picker.list_state.selected(), Some(1));

    picker.next();
    assert_eq!(picker.list_state.selected(), Some(2));

    picker.next();
    assert_eq!(picker.list_state.selected(), Some(2));

    picker.previous();
    assert_eq!(picker.list_state.selected(), Some(1));

    picker.previous();
    assert_eq!(picker.list_state.selected(), Some(0));

    picker.previous();
    assert_eq!(picker.list_state.selected(), Some(0));
}

#[test]
fn test_account_picker_filter_by_prefix() {
    let accounts = vec!["Checking".into(), "Savings".into(), "Credit".into()];
    let mut picker = StringPicker::new(accounts);

    picker.input.text = "sa".into();
    picker.update_filter();

    assert_eq!(picker.filtered, vec!["Savings"]);
    assert_eq!(picker.list_state.selected(), Some(0));
}
