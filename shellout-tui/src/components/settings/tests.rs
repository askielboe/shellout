use super::*;

#[test]
fn test_is_valid_date_valid() {
    assert!(is_valid_date("2025-01-15"));
    assert!(is_valid_date("2024-12-31"));
    assert!(is_valid_date("1900-01-01"));
    assert!(is_valid_date("2100-12-31"));
}

#[test]
fn test_is_valid_date_invalid_format() {
    assert!(!is_valid_date("2025-1-15"));
    assert!(!is_valid_date("25-01-15"));
    assert!(!is_valid_date("2025/01/15"));
    assert!(!is_valid_date("2025-01"));
    assert!(!is_valid_date(""));
    assert!(!is_valid_date("not-a-date"));
}

#[test]
fn test_is_valid_date_invalid_values() {
    assert!(!is_valid_date("2025-00-15"));
    assert!(!is_valid_date("2025-13-15"));
    assert!(!is_valid_date("2025-01-00"));
    assert!(!is_valid_date("2025-01-32"));
    assert!(!is_valid_date("1899-01-15"));
    assert!(!is_valid_date("2101-01-15"));
}

#[test]
fn test_new_without_date() {
    let view = SettingsView::new(None, None);
    assert!(view.budget_start_date.is_none());
    assert!(!view.editing);
    assert!(view.input.is_empty());
    assert!(view.error_message.is_none());
}

#[test]
fn test_new_with_date() {
    let view = SettingsView::new(Some("2025-01-01".to_string()), None);
    assert_eq!(view.budget_start_date, Some("2025-01-01".to_string()));
}

#[test]
fn test_start_editing_populates_input() {
    let mut view = SettingsView::new(Some("2025-01-01".to_string()), None);
    view.start_editing();
    assert!(view.editing);
    assert_eq!(view.input, "2025-01-01");
}

#[test]
fn test_start_editing_clears_error() {
    let mut view = SettingsView::new(None, None);
    view.error_message = Some("test error".to_string());
    view.start_editing();
    assert!(view.error_message.is_none());
}

#[test]
fn test_cancel_editing() {
    let mut view = SettingsView::new(Some("2025-01-01".to_string()), None);
    view.start_editing();
    view.input = "2025-06-15".to_string();
    view.cancel_editing();
    assert!(!view.editing);
    assert!(view.input.is_empty());
    assert_eq!(view.budget_start_date, Some("2025-01-01".to_string()));
}

#[test]
fn test_confirm_editing_valid_date() {
    let mut view = SettingsView::new(None, None);
    view.start_editing();
    view.input = "2025-06-15".to_string();
    let result = view.confirm_editing();
    assert_eq!(
        result,
        Some((SettingKey::BudgetStartDate, "2025-06-15".to_string()))
    );
    assert_eq!(view.budget_start_date, Some("2025-06-15".to_string()));
    assert!(!view.editing);
    assert!(view.error_message.is_none());
}

#[test]
fn test_confirm_editing_empty_clears_date() {
    let mut view = SettingsView::new(Some("2025-01-01".to_string()), None);
    view.start_editing();
    view.input.clear();
    let result = view.confirm_editing();
    assert_eq!(result, Some((SettingKey::BudgetStartDate, String::new())));
    assert!(view.budget_start_date.is_none());
}

#[test]
fn test_confirm_editing_invalid_date_shows_error() {
    let mut view = SettingsView::new(None, None);
    view.start_editing();
    view.input = "invalid".to_string();
    let result = view.confirm_editing();
    assert!(result.is_none());
    assert!(view.editing);
    assert!(view.error_message.is_some());
    assert!(view.budget_start_date.is_none());
}

#[test]
fn test_confirm_editing_trims_whitespace() {
    let mut view = SettingsView::new(None, None);
    view.start_editing();
    view.input = "  2025-06-15  ".to_string();
    let result = view.confirm_editing();
    assert_eq!(
        result,
        Some((SettingKey::BudgetStartDate, "2025-06-15".to_string()))
    );
}

#[test]
fn test_push_pop_char() {
    let mut view = SettingsView::new(None, None);
    view.push_char('a');
    view.push_char('b');
    assert_eq!(view.input, "ab");
    view.pop_char();
    assert_eq!(view.input, "a");
}

#[test]
fn test_clear_value() {
    let mut view = SettingsView::new(Some("2025-01-01".to_string()), None);
    let result = view.clear_value();
    assert_eq!(result, Some((SettingKey::BudgetStartDate, String::new())));
    assert!(view.budget_start_date.is_none());
}

#[test]
fn test_mask_password() {
    assert_eq!(mask_password("test"), "••••");
    assert_eq!(mask_password(""), "");
    assert_eq!(mask_password("a".repeat(30).as_str()), "•".repeat(20));
}

#[test]
fn test_navigate_settings() {
    let mut view = SettingsView::new(None, None);
    assert_eq!(view.selected_key(), Some(SettingKey::BudgetStartDate));
    view.move_down();
    assert_eq!(view.selected_key(), Some(SettingKey::BufferTarget));
    view.move_down();
    assert_eq!(view.selected_key(), Some(SettingKey::SpiirUsername));
    view.move_down();
    assert_eq!(view.selected_key(), Some(SettingKey::SpiirPassword));
    view.move_up();
    assert_eq!(view.selected_key(), Some(SettingKey::SpiirUsername));
}
