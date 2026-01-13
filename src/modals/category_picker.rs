use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::Line,
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::action::Action;
use crate::input::TextInput;
use crate::picker::{fuzzy_match, fuzzy_score};
use crate::state::AppState;

use super::{Modal, ModalResult};

pub struct CategoryPickerModal {
    pub input: TextInput,
    all_categories: Vec<String>,
    pub filtered: Vec<String>,
    pub list_state: ListState,
}

impl CategoryPickerModal {
    pub fn new(categories: Vec<String>) -> Self {
        let filtered = categories.clone();
        let mut modal = Self {
            input: TextInput::new(),
            all_categories: categories,
            filtered,
            list_state: ListState::default(),
        };
        if !modal.filtered.is_empty() {
            modal.list_state.select(Some(0));
        }
        modal
    }

    fn update_filter(&mut self) {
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

    fn next(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1).min(self.filtered.len() - 1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn previous(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn selected(&self) -> Option<&str> {
        self.list_state.selected()
            .and_then(|i| self.filtered.get(i))
            .map(|s| s.as_str())
    }

    fn input_or_selected(&self) -> &str {
        if !self.input.text.is_empty() && (self.filtered.is_empty() || self.list_state.selected().is_none()) {
            &self.input.text
        } else {
            self.selected().unwrap_or(&self.input.text)
        }
    }
}

impl Modal for CategoryPickerModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Enter => {
                let category = self.input_or_selected().to_string();
                ModalResult::Action(Action::ApplyCategory(category))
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
                let changed = self.input.handle_key(key.code);
                if changed && matches!(key.code, KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete) {
                    self.update_filter();
                }
                ModalResult::Continue
            }
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let popup_width = 50.min(area.width.saturating_sub(4));
        let popup_height = 15.min(area.height.saturating_sub(4));

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Set Category ")
            .title_style(Style::new().bold().fg(Color::Cyan));

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let layout = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(1),
        ]).split(inner);

        let input_block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Yellow))
            .title(" Search ");

        let input_text = Paragraph::new(self.input.text.as_str())
            .block(input_block);
        frame.render_widget(input_text, layout[0]);

        let cursor_x = layout[0].x + 1 + self.input.cursor_pos as u16;
        let cursor_y = layout[0].y + 1;
        frame.set_cursor_position((cursor_x, cursor_y));

        let items: Vec<ListItem> = self.filtered
            .iter()
            .take(popup_height.saturating_sub(5) as usize)
            .map(|cat| ListItem::new(Line::from(cat.as_str())))
            .collect();

        let list = List::new(items)
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, layout[1], &mut self.list_state.clone());
    }

    fn help_text(&self) -> &'static str {
        " Type to search | ↑/↓: select | Enter: apply | Esc: cancel"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEventKind, KeyEventState, KeyModifiers};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    fn test_state() -> AppState {
        AppState::new(vec![], vec![], vec![], vec![], vec![], vec![], vec![], std::path::PathBuf::new())
    }

    #[test]
    fn test_new_with_categories() {
        let modal = CategoryPickerModal::new(vec!["Food".into(), "Transport".into()]);
        assert_eq!(modal.filtered.len(), 2);
        assert_eq!(modal.list_state.selected(), Some(0));
    }

    #[test]
    fn test_new_empty() {
        let modal = CategoryPickerModal::new(vec![]);
        assert!(modal.filtered.is_empty());
        assert_eq!(modal.list_state.selected(), None);
    }

    #[test]
    fn test_navigation_down() {
        let mut modal = CategoryPickerModal::new(vec!["A".into(), "B".into(), "C".into()]);
        assert_eq!(modal.list_state.selected(), Some(0));

        modal.next();
        assert_eq!(modal.list_state.selected(), Some(1));

        modal.next();
        assert_eq!(modal.list_state.selected(), Some(2));

        modal.next();
        assert_eq!(modal.list_state.selected(), Some(2));
    }

    #[test]
    fn test_navigation_up() {
        let mut modal = CategoryPickerModal::new(vec!["A".into(), "B".into(), "C".into()]);
        modal.list_state.select(Some(2));

        modal.previous();
        assert_eq!(modal.list_state.selected(), Some(1));

        modal.previous();
        assert_eq!(modal.list_state.selected(), Some(0));

        modal.previous();
        assert_eq!(modal.list_state.selected(), Some(0));
    }

    #[test]
    fn test_filter_updates_on_input() {
        let mut modal = CategoryPickerModal::new(vec!["Food".into(), "Transport".into(), "Fun".into()]);
        modal.input.text = "Fo".into();
        modal.update_filter();

        assert_eq!(modal.filtered, vec!["Food"]);
    }

    #[test]
    fn test_selected_returns_category() {
        let modal = CategoryPickerModal::new(vec!["Food".into(), "Transport".into()]);
        assert_eq!(modal.selected(), Some("Food"));
    }

    #[test]
    fn test_input_or_selected_uses_selected_when_available() {
        let modal = CategoryPickerModal::new(vec!["Food".into(), "Transport".into()]);
        assert_eq!(modal.input_or_selected(), "Food");
    }

    #[test]
    fn test_input_or_selected_uses_input_when_no_matches() {
        let mut modal = CategoryPickerModal::new(vec!["Food".into()]);
        modal.input.text = "NewCategory".into();
        modal.update_filter();

        assert_eq!(modal.input_or_selected(), "NewCategory");
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = CategoryPickerModal::new(vec!["Food".into()]);
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_enter_applies_category() {
        let mut modal = CategoryPickerModal::new(vec!["Food".into()]);
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());

        match result {
            ModalResult::Action(Action::ApplyCategory(cat)) => assert_eq!(cat, "Food"),
            _ => panic!("Expected ApplyCategory action"),
        }
    }

    #[test]
    fn test_down_navigates() {
        let mut modal = CategoryPickerModal::new(vec!["A".into(), "B".into()]);
        let result = modal.handle_key(key(KeyCode::Down), &test_state());

        assert!(matches!(result, ModalResult::Continue));
        assert_eq!(modal.list_state.selected(), Some(1));
    }

    #[test]
    fn test_typing_filters() {
        let mut modal = CategoryPickerModal::new(vec!["Food".into(), "Fun".into(), "Transport".into()]);
        modal.handle_key(key(KeyCode::Char('F')), &test_state());

        assert_eq!(modal.filtered.len(), 2);
    }
}
