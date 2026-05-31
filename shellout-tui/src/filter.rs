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

        matches.sort_by_key(|m| std::cmp::Reverse(m.1));
        matches.into_iter().map(|(idx, _)| idx).collect()
    }
}

#[cfg(test)]
mod tests;
