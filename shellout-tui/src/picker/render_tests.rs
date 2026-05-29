
use super::*;

#[test]
fn test_category_picker_highlights_selected() {
    let categories = vec!["Food".into(), "Transport".into(), "Shopping".into()];
    let mut picker = CategoryPicker::new(categories);
    picker.next();

    assert_eq!(picker.selected_display(), Some("Transport"));
    assert_eq!(picker.list_state.selected(), Some(1));
}

#[test]
fn test_filtered_list_prefers_shorter_matches() {
    let categories = vec!["Foo".into(), "Food".into(), "Bar".into()];
    let mut picker = CategoryPicker::new(categories);
    picker.input.text = "foo".into();
    picker.update_filter();

    assert_eq!(picker.filtered[0], "Foo");
    assert_eq!(picker.filtered[1], "Food");
    assert!(!picker.filtered.contains(&"Bar".to_string()));
}

#[test]
fn test_picker_shows_all_when_filter_empty() {
    let categories = vec!["A".into(), "B".into(), "C".into()];
    let picker = CategoryPicker::new(categories);

    assert_eq!(picker.filtered.len(), 3);
    assert_eq!(picker.selected_display(), Some("A"));
}

#[test]
fn test_picker_shows_none_when_no_matches() {
    let categories = vec!["Food".into(), "Transport".into()];
    let mut picker = CategoryPicker::new(categories);
    picker.input.text = "xyz".into();
    picker.update_filter();

    assert!(picker.filtered.is_empty());
    assert_eq!(picker.selected_display(), None);
}

#[test]
fn test_navigation_wraps_at_boundaries() {
    let categories = vec!["A".into(), "B".into()];
    let mut picker = CategoryPicker::new(categories);

    picker.previous();
    assert_eq!(picker.list_state.selected(), Some(0));

    picker.next();
    picker.next();
    picker.next();
    assert_eq!(picker.list_state.selected(), Some(1));
}

#[test]
fn test_input_or_selected_returns_custom_input() {
    let categories = vec!["Food".into(), "Transport".into()];
    let mut picker = CategoryPicker::new(categories);
    picker.input.text = "New Category".into();
    picker.update_filter();

    assert_eq!(picker.input_or_selected(), "New Category");
}

#[test]
fn test_scroll_state_initialized_with_item_count() {
    let categories = vec!["A".into(), "B".into(), "C".into()];
    let picker = CategoryPicker::new(categories);

    let debug = format!("{:?}", picker.scroll_state);
    assert!(
        debug.contains("content_length: 3"),
        "scroll_state should have content_length: 3, got: {}",
        debug
    );
}

#[test]
fn test_scroll_state_initialized_empty() {
    let picker = CategoryPicker::new(vec![]);

    let debug = format!("{:?}", picker.scroll_state);
    assert!(
        debug.contains("content_length: 0"),
        "scroll_state should have content_length: 0, got: {}",
        debug
    );
}

#[test]
fn test_scroll_state_updates_on_next() {
    let categories = vec!["A".into(), "B".into(), "C".into()];
    let mut picker = CategoryPicker::new(categories);

    let initial = format!("{:?}", picker.scroll_state);
    assert!(
        initial.contains("position: 0"),
        "initial position should be 0, got: {}",
        initial
    );

    picker.next();
    let after_next = format!("{:?}", picker.scroll_state);
    assert!(
        after_next.contains("position: 1"),
        "position should be 1 after next(), got: {}",
        after_next
    );

    picker.next();
    let after_second = format!("{:?}", picker.scroll_state);
    assert!(
        after_second.contains("position: 2"),
        "position should be 2 after second next(), got: {}",
        after_second
    );
}

#[test]
fn test_scroll_state_updates_on_previous() {
    let categories = vec!["A".into(), "B".into(), "C".into()];
    let mut picker = CategoryPicker::new(categories);

    picker.next();
    picker.next();
    let at_end = format!("{:?}", picker.scroll_state);
    assert!(
        at_end.contains("position: 2"),
        "position should be 2, got: {}",
        at_end
    );

    picker.previous();
    let after_prev = format!("{:?}", picker.scroll_state);
    assert!(
        after_prev.contains("position: 1"),
        "position should be 1 after previous(), got: {}",
        after_prev
    );
}

#[test]
fn test_scroll_state_resets_on_filter() {
    let categories = vec!["Apple".into(), "Banana".into(), "Cherry".into()];
    let mut picker = CategoryPicker::new(categories);

    picker.next();
    picker.next();
    let before_filter = format!("{:?}", picker.scroll_state);
    assert!(
        before_filter.contains("position: 2"),
        "position should be 2 before filter, got: {}",
        before_filter
    );

    picker.input.text = "a".into();
    picker.update_filter();

    let after_filter = format!("{:?}", picker.scroll_state);
    assert!(
        after_filter.contains("position: 0"),
        "position should reset to 0 after filter, got: {}",
        after_filter
    );
    assert!(
        after_filter.contains("content_length: 2"),
        "content_length should be 2 (Apple, Banana), got: {}",
        after_filter
    );
}

#[test]
fn test_scroll_state_clamps_at_boundaries() {
    let categories = vec!["A".into(), "B".into()];
    let mut picker = CategoryPicker::new(categories);

    picker.previous();
    let at_start = format!("{:?}", picker.scroll_state);
    assert!(
        at_start.contains("position: 0"),
        "position should stay at 0 when going previous at start, got: {}",
        at_start
    );

    picker.next();
    picker.next();
    picker.next();
    let at_end = format!("{:?}", picker.scroll_state);
    assert!(
        at_end.contains("position: 1"),
        "position should clamp at 1 (last item), got: {}",
        at_end
    );
}
