use crossterm::event::KeyCode;

use crate::input::TextInput;
use crate::picker::fuzzy_score;

/// Inline filter state for list views.
///
/// The filter has two modes:
/// - Editing mode (`active = true`): cursor is in the filter input box
/// - Applied mode (`active = false` but has text): filter is applied, user navigates the filtered list
///
/// When active, displays a search box at the top of the list
/// and filters items in real-time as the user types.
#[derive(Default)]
pub struct FilterState {
    /// Whether in editing mode (cursor in filter input)
    pub active: bool,
    /// Text input for the filter query
    pub input: TextInput,
}

impl FilterState {
    /// Creates a new inactive filter state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Activates editing mode.
    pub fn activate(&mut self) {
        self.active = true;
    }

    /// Deactivates editing mode and clears the input.
    /// This completely removes the filter.
    pub fn deactivate(&mut self) {
        self.active = false;
        self.input = TextInput::default();
    }

    /// Exits editing mode but keeps the filter text.
    /// The filter remains applied, but focus moves to the list.
    pub fn exit_editing(&mut self) {
        self.active = false;
    }

    /// Returns the current filter query.
    pub fn query(&self) -> &str {
        &self.input.text
    }

    /// Returns true if in editing mode (cursor in filter input).
    pub fn is_editing(&self) -> bool {
        self.active
    }

    /// Returns true if there's filter text applied (regardless of editing mode).
    pub fn has_filter(&self) -> bool {
        !self.input.text.is_empty()
    }

    /// Returns true if the filter box should be shown.
    /// This is true when editing or when there's filter text.
    pub fn should_show(&self) -> bool {
        self.active || self.has_filter()
    }

    /// Handles a key event in editing mode.
    /// Returns true if the key was handled.
    pub fn handle_key(&mut self, code: KeyCode) -> bool {
        if !self.active {
            return false;
        }

        match code {
            KeyCode::Enter => {
                // Exit editing mode but keep filter applied
                self.exit_editing();
                true
            }
            KeyCode::Esc => {
                // Clear filter completely
                self.deactivate();
                true
            }
            _ => {
                self.input.handle_key(code);
                true
            }
        }
    }

    /// Filters a list of items, returning indices of matching items sorted by score.
    pub fn filter_indices<T, F>(&self, items: &[T], get_text: F) -> Vec<usize>
    where
        F: Fn(&T) -> String,
    {
        if !self.has_filter() {
            return (0..items.len()).collect();
        }

        let query = self.query();
        let mut matches: Vec<(usize, u32)> = items
            .iter()
            .enumerate()
            .filter_map(|(idx, item)| {
                let text = get_text(item);
                fuzzy_score(query, &text).map(|score| (idx, score))
            })
            .collect();

        matches.sort_by(|a, b| b.1.cmp(&a.1));
        matches.into_iter().map(|(idx, _)| idx).collect()
    }
}

#[cfg(test)]
mod tests {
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
}
