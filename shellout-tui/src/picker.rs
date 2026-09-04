use ratatui::widgets::{ListState, ScrollbarState};

use crate::input::TextInput;

pub use shellout_core::matching::{fuzzy_score, payee_similarity};

pub struct StringPicker {
    pub input: TextInput,
    all_items: Vec<String>,
    pub filtered: Vec<String>,
    pub list_state: ListState,
    pub scroll_state: ScrollbarState,
}

impl Default for StringPicker {
    fn default() -> Self {
        Self {
            input: TextInput::new(),
            all_items: Vec::new(),
            filtered: Vec::new(),
            list_state: ListState::default(),
            scroll_state: ScrollbarState::new(0),
        }
    }
}

impl StringPicker {
    pub fn new(items: Vec<String>) -> Self {
        let filtered = items.clone();
        let len = filtered.len();
        let mut picker = Self {
            input: TextInput::new(),
            all_items: items,
            filtered,
            list_state: ListState::default(),
            scroll_state: ScrollbarState::new(len),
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
                fuzzy_score(&self.input.text, item).map(|score| (item.clone(), score))
            })
            .collect();

        matches.sort_by_key(|m| std::cmp::Reverse(m.1));
        self.filtered = matches.into_iter().map(|(item, _)| item).collect();
        self.scroll_state = ScrollbarState::new(self.filtered.len());

        if self.filtered.is_empty() {
            self.list_state.select(None);
        } else {
            self.list_state.select(Some(0));
            self.scroll_state = self.scroll_state.position(0);
        }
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

    pub fn selected_item(&self) -> Option<&String> {
        self.list_state
            .selected()
            .and_then(|i| self.filtered.get(i))
    }

    pub fn selected_display(&self) -> Option<&str> {
        self.selected_item().map(String::as_str)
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
}

pub type CategoryPicker = StringPicker;
pub type PayeePicker = StringPicker;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod render_tests;
