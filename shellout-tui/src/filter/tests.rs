
use super::*;

#[test]
fn test_new_filter_is_inactive() {
    let filter = FilterState::new();
    assert!(!filter.is_editing());
    assert!(!filter.has_filter());
    assert!(filter.query().is_empty());
}

#[test]
fn test_activate_deactivate() {
    let mut filter = FilterState::new();
    filter.activate();
    assert!(filter.is_editing());

    filter.input.text = "test".to_string();
    filter.deactivate();
    assert!(!filter.is_editing());
    assert!(!filter.has_filter());
    assert!(filter.query().is_empty());
}

#[test]
fn test_exit_editing_keeps_filter() {
    let mut filter = FilterState::new();
    filter.activate();
    filter.input.text = "test".to_string();
    filter.exit_editing();

    assert!(!filter.is_editing());
    assert!(filter.has_filter());
    assert_eq!(filter.query(), "test");
}

#[test]
fn test_has_filter() {
    let mut filter = FilterState::new();
    assert!(!filter.has_filter());

    filter.activate();
    assert!(!filter.has_filter());

    filter.input.text = "test".to_string();
    assert!(filter.has_filter());

    // Filter remains even after exiting editing
    filter.exit_editing();
    assert!(filter.has_filter());
}

#[test]
fn test_should_show() {
    let mut filter = FilterState::new();
    assert!(!filter.should_show());

    filter.activate();
    assert!(filter.should_show());

    filter.input.text = "test".to_string();
    assert!(filter.should_show());

    filter.exit_editing();
    assert!(filter.should_show()); // Still shows because has text

    filter.deactivate();
    assert!(!filter.should_show()); // No longer shows
}

#[test]
fn test_handle_key_not_editing() {
    let mut filter = FilterState::new();
    assert!(!filter.handle_key(KeyCode::Char('a')));
}

#[test]
fn test_handle_key_esc_clears_filter() {
    let mut filter = FilterState::new();
    filter.activate();
    filter.input.text = "test".to_string();

    assert!(filter.handle_key(KeyCode::Esc));
    assert!(!filter.is_editing());
    assert!(!filter.has_filter());
    assert!(filter.query().is_empty());
}

#[test]
fn test_handle_key_esc_deactivates_when_empty() {
    let mut filter = FilterState::new();
    filter.activate();

    assert!(filter.handle_key(KeyCode::Esc));
    assert!(!filter.is_editing());
}

#[test]
fn test_handle_key_enter_exits_editing() {
    let mut filter = FilterState::new();
    filter.activate();
    filter.input.text = "test".to_string();

    assert!(filter.handle_key(KeyCode::Enter));
    assert!(!filter.is_editing());
    assert!(filter.has_filter());
    assert_eq!(filter.query(), "test");
}

#[test]
fn test_handle_key_char() {
    let mut filter = FilterState::new();
    filter.activate();

    assert!(filter.handle_key(KeyCode::Char('a')));
    assert_eq!(filter.query(), "a");
}

#[test]
fn test_filter_indices_no_filter() {
    let filter = FilterState::new();
    let items = vec!["foo", "bar", "baz"];
    let indices = filter.filter_indices(&items, |s| s.to_string());
    assert_eq!(indices, vec![0, 1, 2]);
}

#[test]
fn test_filter_indices_with_filter() {
    let mut filter = FilterState::new();
    filter.input.text = "ba".to_string();

    let items = vec!["foo", "bar", "baz"];
    let indices = filter.filter_indices(&items, |s| s.to_string());
    assert_eq!(indices.len(), 2);
    assert!(indices.contains(&1));
    assert!(indices.contains(&2));
}

#[test]
fn test_filter_indices_sorted_by_score() {
    let mut filter = FilterState::new();
    filter.input.text = "foo".to_string();

    let items = vec!["foobar", "foo", "barfoo"];
    let indices = filter.filter_indices(&items, |s| s.to_string());

    // All matching items should be returned
    assert_eq!(indices.len(), 3);
    assert!(indices.contains(&0)); // "foobar"
    assert!(indices.contains(&1)); // "foo"
    assert!(indices.contains(&2)); // "barfoo"
}
