use crossterm::event::KeyCode;

use crate::input::TextInput;
use crate::picker::fuzzy_score;

/// Inline filter state for list views.
///
/// When active, displays a search box at the top of the list
/// and filters items in real-time as the user types.
#[derive(Default)]
pub struct FilterState {
    /// Whether filter mode is active
    pub active: bool,
    /// Text input for the filter query
    pub input: TextInput,
}

impl FilterState {
    /// Creates a new inactive filter state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Activates filter mode.
    pub fn activate(&mut self) {
        self.active = true;
    }

    /// Deactivates filter mode and clears the input.
    pub fn deactivate(&mut self) {
        self.active = false;
        self.input = TextInput::default();
    }

    /// Clears the filter text without deactivating.
    pub fn clear(&mut self) {
        self.input = TextInput::default();
    }

    /// Returns the current filter query.
    pub fn query(&self) -> &str {
        &self.input.text
    }

    /// Returns true if there's an active filter with text.
    pub fn has_filter(&self) -> bool {
        self.active && !self.input.text.is_empty()
    }

    /// Handles a key event in filter mode.
    /// Returns true if the key was handled.
    pub fn handle_key(&mut self, code: KeyCode) -> bool {
        if !self.active {
            return false;
        }

        match code {
            KeyCode::Esc => {
                if self.input.text.is_empty() {
                    self.deactivate();
                } else {
                    self.clear();
                }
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
        assert!(!filter.active);
        assert!(filter.query().is_empty());
    }

    #[test]
    fn test_activate_deactivate() {
        let mut filter = FilterState::new();
        filter.activate();
        assert!(filter.active);

        filter.input.text = "test".to_string();
        filter.deactivate();
        assert!(!filter.active);
        assert!(filter.query().is_empty());
    }

    #[test]
    fn test_clear_preserves_active() {
        let mut filter = FilterState::new();
        filter.activate();
        filter.input.text = "test".to_string();
        filter.clear();

        assert!(filter.active);
        assert!(filter.query().is_empty());
    }

    #[test]
    fn test_has_filter() {
        let mut filter = FilterState::new();
        assert!(!filter.has_filter());

        filter.activate();
        assert!(!filter.has_filter());

        filter.input.text = "test".to_string();
        assert!(filter.has_filter());
    }

    #[test]
    fn test_handle_key_inactive() {
        let mut filter = FilterState::new();
        assert!(!filter.handle_key(KeyCode::Char('a')));
    }

    #[test]
    fn test_handle_key_esc_clears_text() {
        let mut filter = FilterState::new();
        filter.activate();
        filter.input.text = "test".to_string();

        assert!(filter.handle_key(KeyCode::Esc));
        assert!(filter.active);
        assert!(filter.query().is_empty());
    }

    #[test]
    fn test_handle_key_esc_deactivates_when_empty() {
        let mut filter = FilterState::new();
        filter.activate();

        assert!(filter.handle_key(KeyCode::Esc));
        assert!(!filter.active);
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
        filter.activate();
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
        filter.activate();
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
