use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
};

use crate::action::Action;
use crate::input::TextInput;
use crate::models::Transaction;
use crate::picker::fuzzy_score;
use crate::state::AppState;
use crate::suggestion::CategorySuggester;

use super::{ModalResult, render_popup_frame_top};

pub struct CategoryPickerModal {
    input: TextInput,
    suggester: CategorySuggester,
    filtered: Vec<String>,
    list_state: ListState,
    all_categories: Vec<String>,
    bulk: bool,
    reassign_from: Option<String>,
    create_new_selected: bool,
    current_category: Option<String>,
}

impl CategoryPickerModal {
    pub fn new(
        categories: Vec<String>,
        current_transaction: Option<&Transaction>,
        all_transactions: &[Transaction],
    ) -> Self {
        let current_category = current_transaction.and_then(|tx| {
            let cat = tx.display_category();
            if cat.is_empty() {
                None
            } else {
                Some(cat.to_string())
            }
        });

        let suggester = if let Some(tx) = current_transaction {
            CategorySuggester::new(tx, all_transactions)
        } else {
            CategorySuggester::empty()
        };

        let filtered = Self::merge_categories(suggester.sorted_categories(), &categories);

        let mut list_state = ListState::default();
        if !filtered.is_empty() {
            list_state.select(Some(0));
        }

        Self {
            input: TextInput::new(),
            suggester,
            filtered,
            list_state,
            all_categories: categories,
            bulk: false,
            reassign_from: None,
            create_new_selected: false,
            current_category,
        }
    }

    pub fn new_for_reassign(categories: Vec<String>, old_category: String) -> Self {
        let suggester = CategorySuggester::empty();
        let filtered = categories.clone();

        let mut list_state = ListState::default();
        if !filtered.is_empty() {
            list_state.select(Some(0));
        }

        Self {
            input: TextInput::new(),
            suggester,
            filtered,
            list_state,
            all_categories: categories,
            bulk: false,
            reassign_from: Some(old_category),
            create_new_selected: false,
            current_category: None,
        }
    }

    pub fn new_bulk(
        categories: Vec<String>,
        first_transaction: Option<&Transaction>,
        all_transactions: &[Transaction],
    ) -> Self {
        let mut modal = Self::new(categories, first_transaction, all_transactions);
        modal.bulk = true;
        modal
    }

    fn merge_categories(sorted: Vec<String>, all: &[String]) -> Vec<String> {
        if sorted.is_empty() {
            return all.to_vec();
        }
        let mut result = sorted;
        for cat in all {
            if !result.contains(cat) {
                result.push(cat.clone());
            }
        }
        result
    }

    fn update_filter(&mut self) {
        let query = &self.input.text;

        if query.is_empty() {
            self.filtered =
                Self::merge_categories(self.suggester.sorted_categories(), &self.all_categories);
        } else {
            self.filtered = self.suggester.rerank_with_query(query);
            if self.filtered.is_empty() {
                let mut scored: Vec<_> = self
                    .all_categories
                    .iter()
                    .filter_map(|cat| fuzzy_score(query, cat).map(|s| (cat.clone(), s)))
                    .collect();
                scored.sort_by_key(|s| std::cmp::Reverse(s.1));
                self.filtered = scored.into_iter().map(|(c, _)| c).collect();
            }
        }

        self.create_new_selected = false;
        if self.filtered.is_empty() {
            self.list_state.select(None);
        } else {
            self.list_state.select(Some(0));
        }
    }

    fn has_create_new_option(&self) -> bool {
        !self.input.text.is_empty() && !self.input.text.trim().is_empty()
    }

    fn next(&mut self) {
        if self.create_new_selected {
            return;
        }
        if self.filtered.is_empty() {
            if self.has_create_new_option() {
                self.create_new_selected = true;
            }
            return;
        }
        let current = self.list_state.selected().unwrap_or(0);
        if current >= self.filtered.len() - 1 {
            if self.has_create_new_option() {
                self.list_state.select(None);
                self.create_new_selected = true;
            }
        } else {
            self.list_state.select(Some(current + 1));
        }
    }

    fn previous(&mut self) {
        if self.create_new_selected {
            self.create_new_selected = false;
            if !self.filtered.is_empty() {
                self.list_state.select(Some(self.filtered.len() - 1));
            }
            return;
        }
        if self.filtered.is_empty() {
            return;
        }
        let current = self.list_state.selected().unwrap_or(0);
        let prev = current.saturating_sub(1);
        self.list_state.select(Some(prev));
    }

    fn selected(&self) -> Option<&str> {
        self.list_state
            .selected()
            .and_then(|i| self.filtered.get(i))
            .map(|s| s.as_str())
    }

    fn result_category(&self) -> String {
        if self.create_new_selected {
            return self.input.text.trim().to_string();
        }

        if !self.input.text.is_empty() {
            if let Some(selected) = self.selected() {
                return selected.to_string();
            }
            return self.input.text.clone();
        }

        if let Some(selected) = self.selected() {
            return selected.to_string();
        }

        if let Some(suggestion) = self.suggester.top_suggestion() {
            return suggestion.to_string();
        }

        self.input.text.clone()
    }

    fn placeholder(&self) -> Option<&str> {
        if self.input.text.is_empty() {
            self.suggester.top_suggestion()
        } else {
            None
        }
    }
}

impl CategoryPickerModal {
    pub(crate) fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Enter => {
                let category = self.result_category();
                if let Some(ref old_category) = self.reassign_from {
                    ModalResult::Action(Action::DeleteCategoryReassign(
                        old_category.clone(),
                        category,
                    ))
                } else if self.bulk {
                    ModalResult::Action(Action::ApplyCategoryBulk(category))
                } else {
                    ModalResult::Action(Action::ApplyCategory(category))
                }
            }
            KeyCode::Down | KeyCode::Tab => {
                self.next();
                ModalResult::Continue
            }
            KeyCode::Up | KeyCode::BackTab => {
                self.previous();
                ModalResult::Continue
            }
            _ => {
                if self.input.handle_key(key.code) {
                    self.update_filter();
                }
                ModalResult::Continue
            }
        }
    }

    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let title = if self.reassign_from.is_some() {
            " Reassign to Category "
        } else if self.bulk {
            " Set Category (bulk) "
        } else {
            " Set Category "
        };
        let border_color = if self.reassign_from.is_some() {
            Color::Red
        } else {
            Color::Cyan
        };
        let inner = render_popup_frame_top(frame, area, 50, 15, title, border_color);

        let layout = Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).split(inner);

        let input_block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Yellow))
            .title(" Search ");

        let input_inner = input_block.inner(layout[0]);
        frame.render_widget(input_block, layout[0]);

        let display_text: Line = if self.input.text.is_empty() {
            if let Some(placeholder) = self.placeholder() {
                Line::from(Span::styled(placeholder, Style::new().fg(Color::DarkGray)))
            } else {
                Line::from("")
            }
        } else {
            Line::from(self.input.text.as_str())
        };

        let input_text = Paragraph::new(display_text);
        frame.render_widget(input_text, input_inner);

        let cursor_x = input_inner.x + self.input.cursor_display_offset() as u16;
        let cursor_y = input_inner.y;
        frame.set_cursor_position((cursor_x, cursor_y));

        let has_create_option = self.has_create_new_option();
        let max_items = inner.height.saturating_sub(4) as usize;
        let category_limit = if has_create_option {
            max_items.saturating_sub(1)
        } else {
            max_items
        };

        let mut items: Vec<ListItem> = self
            .filtered
            .iter()
            .take(category_limit)
            .map(|cat| {
                let is_current = self.current_category.as_ref().is_some_and(|c| c == cat);
                if is_current {
                    ListItem::new(Line::from(vec![
                        Span::styled("✓ ", Style::new().fg(Color::DarkGray)),
                        Span::raw(cat.as_str()),
                    ]))
                } else {
                    ListItem::new(Line::from(cat.as_str()))
                }
            })
            .collect();

        if has_create_option {
            let create_text = format!("+ Create: {}", self.input.text.trim());
            let style = Style::new().fg(Color::Green);
            items.push(ListItem::new(Line::from(Span::styled(create_text, style))));
        }

        let mut render_state = self.list_state.clone();
        if self.create_new_selected {
            render_state.select(Some(items.len() - 1));
        }

        let list = List::new(items)
            .highlight_style(
                Style::new()
                    .add_modifier(Modifier::REVERSED)
                    .fg(Color::Cyan),
            )
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, layout[1], &mut render_state);
    }

    pub(crate) fn handle_mouse_scroll(&mut self, delta: i16) {
        crate::navigation::scroll_list_viewport(
            &mut self.list_state,
            delta,
            self.filtered.len(),
            14,
        );
    }

    pub(crate) fn help_text(&self) -> &'static str {
        " Type to search | ↓ to create new | Enter: apply | Esc: cancel"
    }
}

#[cfg(test)]
mod tests;
