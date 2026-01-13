use crossterm::event::KeyCode;
use ratatui::widgets::ListState;

use crate::input::TextInput;

pub fn fuzzy_match(query: &str, target: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let query_lower = query.to_lowercase();
    let target_lower = target.to_lowercase();

    let mut query_chars = query_lower.chars().peekable();
    for c in target_lower.chars() {
        if query_chars.peek() == Some(&c) {
            query_chars.next();
        }
    }
    query_chars.peek().is_none()
}

pub fn fuzzy_score(query: &str, target: &str) -> i32 {
    if query.is_empty() {
        return 0;
    }
    let query_lower = query.to_lowercase();
    let target_lower = target.to_lowercase();

    if target_lower.starts_with(&query_lower) {
        return 1000 - target.len() as i32;
    }
    if target_lower.contains(&query_lower) {
        return 500 - target.len() as i32;
    }

    let mut score = 0;
    let mut query_chars = query_lower.chars().peekable();
    let mut prev_matched = false;

    for c in target_lower.chars() {
        if query_chars.peek() == Some(&c) {
            query_chars.next();
            score += if prev_matched { 20 } else { 10 };
            prev_matched = true;
        } else {
            prev_matched = false;
        }
    }

    score - target.len() as i32
}

#[derive(Default)]
pub struct CategoryPicker {
    pub input: TextInput,
    all_categories: Vec<String>,
    pub filtered: Vec<String>,
    pub list_state: ListState,
}

impl CategoryPicker {
    pub fn new(categories: Vec<String>) -> Self {
        let filtered = categories.clone();
        let mut picker = Self {
            input: TextInput::new(),
            all_categories: categories,
            filtered,
            list_state: ListState::default(),
        };
        if !picker.filtered.is_empty() {
            picker.list_state.select(Some(0));
        }
        picker
    }

    pub fn update_filter(&mut self) {
        let mut matches: Vec<_> = self.all_categories
            .iter()
            .filter(|cat| fuzzy_match(&self.input.text, cat))
            .map(|cat| (cat.clone(), fuzzy_score(&self.input.text, cat)))
            .collect();

        matches.sort_by(|a, b| b.1.cmp(&a.1));
        self.filtered = matches.into_iter().map(|(cat, _)| cat).collect();

        if self.filtered.is_empty() {
            self.list_state.select(None);
        } else {
            self.list_state.select(Some(0));
        }
    }

    pub fn handle_key(&mut self, key: KeyCode) -> bool {
        let changed = self.input.handle_key(key);
        if changed && matches!(key, KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete) {
            self.update_filter();
        }
        changed
    }

    pub fn next(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1).min(self.filtered.len() - 1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn previous(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn selected(&self) -> Option<&str> {
        self.list_state.selected()
            .and_then(|i| self.filtered.get(i))
            .map(|s| s.as_str())
    }

    pub fn input_or_selected(&self) -> &str {
        if !self.input.text.is_empty() && (self.filtered.is_empty() || self.list_state.selected().is_none()) {
            &self.input.text
        } else {
            self.selected().unwrap_or(&self.input.text)
        }
    }
}

#[derive(Default)]
pub struct AccountPicker {
    pub input: TextInput,
    all_accounts: Vec<String>,
    pub filtered: Vec<String>,
    pub list_state: ListState,
}

impl AccountPicker {
    pub fn new(accounts: Vec<String>) -> Self {
        let filtered = accounts.clone();
        let mut picker = Self {
            input: TextInput::new(),
            all_accounts: accounts,
            filtered,
            list_state: ListState::default(),
        };
        if !picker.filtered.is_empty() {
            picker.list_state.select(Some(0));
        }
        picker
    }

    pub fn update_filter(&mut self) {
        let mut matches: Vec<_> = self.all_accounts
            .iter()
            .filter(|acc| fuzzy_match(&self.input.text, acc))
            .map(|acc| (acc.clone(), fuzzy_score(&self.input.text, acc)))
            .collect();

        matches.sort_by(|a, b| b.1.cmp(&a.1));
        self.filtered = matches.into_iter().map(|(acc, _)| acc).collect();

        if self.filtered.is_empty() {
            self.list_state.select(None);
        } else {
            self.list_state.select(Some(0));
        }
    }

    pub fn handle_key(&mut self, key: KeyCode) -> bool {
        let changed = self.input.handle_key(key);
        if changed && matches!(key, KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete) {
            self.update_filter();
        }
        changed
    }

    pub fn next(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1).min(self.filtered.len() - 1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn previous(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn selected(&self) -> Option<&str> {
        self.list_state.selected()
            .and_then(|i| self.filtered.get(i))
            .map(|s| s.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fuzzy_match_empty_query_matches_all() {
        assert!(fuzzy_match("", "anything"));
        assert!(fuzzy_match("", ""));
    }

    #[test]
    fn test_fuzzy_match_exact_match() {
        assert!(fuzzy_match("test", "test"));
        assert!(fuzzy_match("food", "food"));
    }

    #[test]
    fn test_fuzzy_match_substring() {
        assert!(fuzzy_match("foo", "foobar"));
        assert!(fuzzy_match("bar", "foobar"));
    }

    #[test]
    fn test_fuzzy_match_character_sequence() {
        assert!(fuzzy_match("fb", "foobar"));
        assert!(fuzzy_match("fob", "foobar"));
        assert!(fuzzy_match("fbr", "foobar"));
    }

    #[test]
    fn test_fuzzy_match_case_insensitive() {
        assert!(fuzzy_match("FOO", "foobar"));
        assert!(fuzzy_match("foo", "FOOBAR"));
        assert!(fuzzy_match("FoO", "FoObAr"));
    }

    #[test]
    fn test_fuzzy_match_no_match() {
        assert!(!fuzzy_match("xyz", "foobar"));
        assert!(!fuzzy_match("fob", "food"));
    }

    #[test]
    fn test_fuzzy_score_prefix_match_highest() {
        let prefix_score = fuzzy_score("foo", "foobar");
        let substring_score = fuzzy_score("bar", "foobar");
        let char_sequence_score = fuzzy_score("fbr", "foobar");

        assert!(prefix_score > substring_score);
        assert!(substring_score > char_sequence_score);
    }

    #[test]
    fn test_fuzzy_score_prefers_shorter_matches() {
        let short = fuzzy_score("foo", "foo");
        let long = fuzzy_score("foo", "foobar");

        assert!(short > long);
    }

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
        let categories = vec!["Foobar".into(), "Food".into(), "Frozen".into()];
        let mut picker = CategoryPicker::new(categories);

        picker.input.text = "fo".into();
        picker.update_filter();

        assert_eq!(picker.filtered[0], "Food");
        assert!(picker.filtered.contains(&"Foobar".to_string()));
        assert!(picker.filtered.contains(&"Frozen".to_string()));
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
    fn test_category_picker_selected() {
        let categories = vec!["Food".into(), "Transport".into()];
        let mut picker = CategoryPicker::new(categories);

        assert_eq!(picker.selected(), Some("Food"));

        picker.next();
        assert_eq!(picker.selected(), Some("Transport"));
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
    fn test_category_picker_handle_key() {
        let categories = vec!["Food".into(), "Transport".into(), "Shopping".into()];
        let mut picker = CategoryPicker::new(categories);

        picker.handle_key(KeyCode::Char('f'));
        picker.handle_key(KeyCode::Char('o'));
        assert_eq!(picker.input.text, "fo");
        assert_eq!(picker.filtered, vec!["Food"]);

        picker.handle_key(KeyCode::Backspace);
        assert_eq!(picker.input.text, "f");
        assert_eq!(picker.filtered.len(), 1);
    }

    #[test]
    fn test_category_picker_handle_delete_updates_filter() {
        let categories = vec!["Food".into(), "Transport".into(), "Shopping".into()];
        let mut picker = CategoryPicker::new(categories);

        picker.handle_key(KeyCode::Char('f'));
        picker.handle_key(KeyCode::Char('x'));
        assert_eq!(picker.input.text, "fx");
        assert!(picker.filtered.is_empty());

        picker.input.cursor_pos = 1;
        picker.handle_key(KeyCode::Delete);
        assert_eq!(picker.input.text, "f");
        assert_eq!(picker.filtered.len(), 1);
    }

    #[test]
    fn test_account_picker_initialization() {
        let accounts = vec!["Checking".into(), "Savings".into(), "Credit".into()];
        let picker = AccountPicker::new(accounts.clone());

        assert_eq!(picker.filtered, accounts);
        assert_eq!(picker.list_state.selected(), Some(0));
    }

    #[test]
    fn test_account_picker_empty_initialization() {
        let picker = AccountPicker::new(vec![]);

        assert!(picker.filtered.is_empty());
        assert_eq!(picker.list_state.selected(), None);
    }

    #[test]
    fn test_account_picker_handle_key() {
        let accounts = vec!["Checking".into(), "Savings".into(), "Credit".into()];
        let mut picker = AccountPicker::new(accounts);

        picker.handle_key(KeyCode::Char('c'));
        assert_eq!(picker.input.text, "c");
        assert_eq!(picker.filtered.len(), 2);

        picker.handle_key(KeyCode::Char('r'));
        assert_eq!(picker.input.text, "cr");
        assert_eq!(picker.filtered, vec!["Credit"]);

        picker.handle_key(KeyCode::Backspace);
        picker.handle_key(KeyCode::Backspace);
        assert_eq!(picker.input.text, "");
        assert_eq!(picker.filtered.len(), 3);
    }

    #[test]
    fn test_account_picker_navigation() {
        let accounts = vec!["A".into(), "B".into(), "C".into()];
        let mut picker = AccountPicker::new(accounts);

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
    fn test_account_picker_selected() {
        let accounts = vec!["Checking".into(), "Savings".into()];
        let mut picker = AccountPicker::new(accounts);

        assert_eq!(picker.selected(), Some("Checking"));

        picker.next();
        assert_eq!(picker.selected(), Some("Savings"));
    }

    #[test]
    fn test_account_picker_filter_by_prefix() {
        let accounts = vec!["Checking".into(), "Savings".into(), "Credit".into()];
        let mut picker = AccountPicker::new(accounts);

        picker.input.text = "sa".into();
        picker.update_filter();

        assert_eq!(picker.filtered, vec!["Savings"]);
        assert_eq!(picker.list_state.selected(), Some(0));
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;

    #[test]
    fn test_category_picker_highlights_selected() {
        let categories = vec!["Food".into(), "Transport".into(), "Shopping".into()];
        let mut picker = CategoryPicker::new(categories);
        picker.next();

        assert_eq!(picker.selected(), Some("Transport"));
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
        assert_eq!(picker.selected(), Some("A"));
    }

    #[test]
    fn test_picker_shows_none_when_no_matches() {
        let categories = vec!["Food".into(), "Transport".into()];
        let mut picker = CategoryPicker::new(categories);
        picker.input.text = "xyz".into();
        picker.update_filter();

        assert!(picker.filtered.is_empty());
        assert_eq!(picker.selected(), None);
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
}
