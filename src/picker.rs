use crossterm::event::KeyCode;
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
};
use ratatui::widgets::{ListState, ScrollbarState};

use crate::input::TextInput;

thread_local! {
    static MATCHER: std::cell::RefCell<Matcher> = std::cell::RefCell::new(Matcher::new(Config::DEFAULT));
    static BUF: std::cell::RefCell<Vec<char>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn fuzzy_score(query: &str, target: &str) -> Option<u32> {
    if query.is_empty() {
        return Some(0);
    }
    MATCHER.with(|m| {
        BUF.with(|b| {
            let mut matcher = m.borrow_mut();
            let mut buf = b.borrow_mut();
            buf.clear();
            let haystack = Utf32Str::new(target, &mut buf);
            let pattern = Pattern::new(
                query,
                CaseMatching::Ignore,
                Normalization::Smart,
                AtomKind::Fuzzy,
            );
            pattern.score(haystack, &mut matcher)
        })
    })
}

pub fn payee_similarity(payee1: &str, payee2: &str) -> u32 {
    if payee1.is_empty() || payee2.is_empty() {
        return 0;
    }

    let p1_lower = payee1.to_lowercase();
    let p2_lower = payee2.to_lowercase();

    if p1_lower == p2_lower {
        return 1000;
    }

    let score1 = fuzzy_score(&p1_lower, &p2_lower).unwrap_or(0);
    let score2 = fuzzy_score(&p2_lower, &p1_lower).unwrap_or(0);

    score1.max(score2).min(1000)
}

#[cfg(test)]
pub fn fuzzy_match(query: &str, target: &str) -> bool {
    fuzzy_score(query, target).is_some()
}

pub struct FuzzyPicker<T> {
    pub input: TextInput,
    all_items: Vec<T>,
    pub filtered: Vec<T>,
    pub list_state: ListState,
    pub scroll_state: ScrollbarState,
    display_fn: fn(&T) -> &str,
}

impl<T> Default for FuzzyPicker<T> {
    fn default() -> Self {
        Self {
            input: TextInput::new(),
            all_items: Vec::new(),
            filtered: Vec::new(),
            list_state: ListState::default(),
            scroll_state: ScrollbarState::new(0),
            display_fn: |_| "",
        }
    }
}

impl<T: Clone> FuzzyPicker<T> {
    pub fn with_display_fn(items: Vec<T>, display_fn: fn(&T) -> &str) -> Self {
        let filtered = items.clone();
        let len = filtered.len();
        let mut picker = Self {
            input: TextInput::new(),
            all_items: items,
            filtered,
            list_state: ListState::default(),
            scroll_state: ScrollbarState::new(len),
            display_fn,
        };
        if !picker.filtered.is_empty() {
            picker.list_state.select(Some(0));
        }
        picker
    }

    pub fn update_filter(&mut self) {
        let mut matches: Vec<_> = self
            .all_items
            .iter()
            .filter_map(|item| {
                fuzzy_score(&self.input.text, (self.display_fn)(item))
                    .map(|score| (item.clone(), score))
            })
            .collect();

        matches.sort_by(|a, b| b.1.cmp(&a.1));
        self.filtered = matches.into_iter().map(|(item, _)| item).collect();
        self.scroll_state = ScrollbarState::new(self.filtered.len());

        if self.filtered.is_empty() {
            self.list_state.select(None);
        } else {
            self.list_state.select(Some(0));
            self.scroll_state = self.scroll_state.position(0);
        }
    }

    #[allow(dead_code)]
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
        self.scroll_state = self.scroll_state.position(i);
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
        self.scroll_state = self.scroll_state.position(i);
    }

    pub fn selected_item(&self) -> Option<&T> {
        self.list_state
            .selected()
            .and_then(|i| self.filtered.get(i))
    }

    pub fn selected_display(&self) -> Option<&str> {
        self.selected_item().map(|item| (self.display_fn)(item))
    }
}

pub type StringPicker = FuzzyPicker<String>;

impl StringPicker {
    pub fn new(items: Vec<String>) -> Self {
        FuzzyPicker::with_display_fn(items, |s| s.as_str())
    }

    pub fn input_or_selected(&self) -> &str {
        if !self.input.text.is_empty()
            && (self.filtered.is_empty() || self.list_state.selected().is_none())
        {
            &self.input.text
        } else {
            self.selected_display().unwrap_or(&self.input.text)
        }
    }

    #[allow(dead_code)]
    pub fn selected(&self) -> Option<&str> {
        self.list_state
            .selected()
            .and_then(|i| self.filtered.get(i))
            .map(|s| s.as_str())
    }
}

pub type CategoryPicker = StringPicker;
pub type PayeePicker = StringPicker;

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
    fn test_fuzzy_score_prefix_better_than_char_sequence() {
        let prefix_score = fuzzy_score("foo", "foobar").unwrap();
        let char_sequence_score = fuzzy_score("fbr", "foobar").unwrap();

        assert!(prefix_score > char_sequence_score);
    }

    #[test]
    fn test_fuzzy_score_returns_scores() {
        assert!(fuzzy_score("foo", "foo").is_some());
        assert!(fuzzy_score("foo", "foobar").is_some());
        assert!(fuzzy_score("xyz", "foo").is_none());
    }

    #[test]
    fn test_fuzzy_score_unicode_danish() {
        let good_match = fuzzy_score("Løn", "Lønoverførsel Løn").unwrap();
        let weak_match = fuzzy_score("Løn", "Wikipedia Gaver & Velgørenhed").unwrap();
        assert!(good_match > weak_match);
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
    fn test_account_picker_handle_key() {
        let accounts = vec!["Checking".into(), "Savings".into(), "Credit".into()];
        let mut picker = StringPicker::new(accounts);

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
    fn test_account_picker_selected() {
        let accounts = vec!["Checking".into(), "Savings".into()];
        let mut picker = StringPicker::new(accounts);

        assert_eq!(picker.selected(), Some("Checking"));

        picker.next();
        assert_eq!(picker.selected(), Some("Savings"));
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

    #[test]
    fn test_generic_picker_with_strings() {
        let items = vec![
            "Apple".to_string(),
            "Banana".to_string(),
            "Cherry".to_string(),
        ];
        let mut picker = FuzzyPicker::with_display_fn(items, |s| s.as_str());

        picker.input.text = "an".to_string();
        picker.update_filter();

        assert_eq!(picker.filtered, vec!["Banana"]);
    }

    #[test]
    fn test_generic_picker_with_structs() {
        #[derive(Clone)]
        struct Item {
            name: String,
            value: i32,
        }

        let items = vec![
            Item {
                name: "Foo".into(),
                value: 1,
            },
            Item {
                name: "Bar".into(),
                value: 2,
            },
        ];

        let mut picker = FuzzyPicker::with_display_fn(items, |i| i.name.as_str());
        picker.input.text = "foo".to_string();
        picker.update_filter();

        assert_eq!(picker.filtered.len(), 1);
        assert_eq!(picker.selected_item().unwrap().value, 1);
    }

    #[test]
    fn test_generic_picker_selected_display() {
        #[derive(Clone)]
        struct Account {
            name: String,
            balance: i32,
        }

        let items = vec![
            Account {
                name: "Checking".into(),
                balance: 1000,
            },
            Account {
                name: "Savings".into(),
                balance: 5000,
            },
        ];

        let mut picker = FuzzyPicker::with_display_fn(items, |a| a.name.as_str());

        assert_eq!(picker.selected_display(), Some("Checking"));

        picker.next();
        assert_eq!(picker.selected_display(), Some("Savings"));
        assert_eq!(picker.selected_item().unwrap().balance, 5000);
    }

    #[test]
    fn test_payee_similarity_exact_match() {
        assert_eq!(payee_similarity("NETTO", "NETTO"), 1000);
    }

    #[test]
    fn test_payee_similarity_case_insensitive() {
        assert_eq!(payee_similarity("Netto", "netto"), 1000);
        assert_eq!(payee_similarity("NETTO", "netto"), 1000);
    }

    #[test]
    fn test_payee_similarity_empty_strings() {
        assert_eq!(payee_similarity("", "NETTO"), 0);
        assert_eq!(payee_similarity("NETTO", ""), 0);
        assert_eq!(payee_similarity("", ""), 0);
    }

    #[test]
    fn test_payee_similarity_partial_match() {
        let score = payee_similarity("NETTO STORE", "NETTO");
        assert!(score > 0, "Expected partial match score > 0, got {}", score);
    }

    #[test]
    fn test_payee_similarity_symmetric() {
        let score1 = payee_similarity("NETTO STORE", "NETTO");
        let score2 = payee_similarity("NETTO", "NETTO STORE");
        assert_eq!(score1, score2);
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
}
