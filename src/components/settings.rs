use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
};

use crate::state::AppState;

pub struct SettingsView {
    pub budget_start_date: Option<String>,
    pub editing: bool,
    pub input: String,
    pub error_message: Option<String>,
    list_state: ListState,
}

impl SettingsView {
    pub fn new(budget_start_date: Option<String>) -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        Self {
            budget_start_date,
            editing: false,
            input: String::new(),
            error_message: None,
            list_state,
        }
    }

    pub fn start_editing(&mut self) {
        self.editing = true;
        self.input = self.budget_start_date.clone().unwrap_or_default();
        self.error_message = None;
    }

    pub fn cancel_editing(&mut self) {
        self.editing = false;
        self.input.clear();
        self.error_message = None;
    }

    pub fn confirm_editing(&mut self) -> Option<String> {
        let trimmed = self.input.trim();
        if trimmed.is_empty() {
            self.editing = false;
            self.budget_start_date = None;
            self.input.clear();
            self.error_message = None;
            Some(String::new())
        } else if is_valid_date(trimmed) {
            self.editing = false;
            self.budget_start_date = Some(trimmed.to_string());
            let result = trimmed.to_string();
            self.input.clear();
            self.error_message = None;
            Some(result)
        } else {
            self.error_message = Some("Invalid date format. Use YYYY-MM-DD".to_string());
            None
        }
    }

    pub fn push_char(&mut self, c: char) {
        self.input.push(c);
    }

    pub fn pop_char(&mut self) {
        self.input.pop();
    }

    pub fn clear_value(&mut self) -> Option<String> {
        self.budget_start_date = None;
        Some(String::new())
    }

    pub fn handle_mouse_scroll(&mut self, _delta: i16) {}

    pub fn handle_mouse_click(&mut self, row: u16, area: Rect) -> bool {
        let header_offset = 1;
        let content_start = area.y + header_offset;
        if row < content_start {
            return false;
        }
        let relative_row = (row - content_start) as usize;
        if relative_row == 0 {
            self.list_state.select(Some(0));
            return true;
        }
        false
    }
}

fn is_valid_date(s: &str) -> bool {
    if s.len() != 10 {
        return false;
    }
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 3 {
        return false;
    }
    let year = parts[0].parse::<u32>();
    let month = parts[1].parse::<u32>();
    let day = parts[2].parse::<u32>();

    match (year, month, day) {
        (Ok(y), Ok(m), Ok(d)) => {
            (1900..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)
        }
        _ => false,
    }
}

impl super::Component for SettingsView {
    fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState, focused: bool) {
        let border_style = if focused {
            Style::new()
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(" Settings ")
            .title_style(Style::new().bold());

        let inner = block.inner(area);
        frame.render_widget(block, area);

        let layout = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .split(inner);

        let date_display = self.budget_start_date.as_deref().unwrap_or("Not set");

        if self.editing {
            let border_color = if self.error_message.is_some() {
                Color::Red
            } else {
                Color::Yellow
            };
            let input_block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::new().fg(border_color))
                .title(" Budget Start Date (YYYY-MM-DD) ");

            let input_area = input_block.inner(layout[0]);
            frame.render_widget(input_block, layout[0]);

            let cursor_line = Line::from(vec![
                Span::raw(&self.input),
                Span::styled(
                    "│",
                    Style::new()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::SLOW_BLINK),
                ),
            ]);
            frame.render_widget(Paragraph::new(cursor_line), input_area);
        } else {
            let items = vec![ListItem::new(Line::from(vec![
                Span::styled("Budget Start Date: ", Style::new().bold()),
                Span::styled(
                    date_display,
                    if self.budget_start_date.is_some() {
                        Style::new().fg(Color::Green)
                    } else {
                        Style::new().fg(Color::DarkGray)
                    },
                ),
            ]))];

            let list = List::new(items)
                .highlight_style(
                    Style::new()
                        .add_modifier(Modifier::REVERSED)
                        .fg(Color::Cyan),
                )
                .highlight_symbol("> ");

            frame.render_stateful_widget(list, layout[0], &mut self.list_state);
        }

        if let Some(ref error) = self.error_message {
            let error_text = Paragraph::new(error.as_str()).style(Style::new().fg(Color::Red));
            frame.render_widget(error_text, layout[1]);
        }

        let help_text = if self.editing {
            "Enter: confirm | Esc: cancel | Backspace: delete"
        } else {
            "Enter: edit | x: clear | Transactions before this date are excluded from budget calculations"
        };

        let help = Paragraph::new(help_text).style(Style::new().fg(Color::DarkGray));
        frame.render_widget(help, layout[2]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_valid_date_valid() {
        assert!(is_valid_date("2025-01-15"));
        assert!(is_valid_date("2024-12-31"));
        assert!(is_valid_date("1900-01-01"));
        assert!(is_valid_date("2100-12-31"));
    }

    #[test]
    fn test_is_valid_date_invalid_format() {
        assert!(!is_valid_date("2025-1-15"));
        assert!(!is_valid_date("25-01-15"));
        assert!(!is_valid_date("2025/01/15"));
        assert!(!is_valid_date("2025-01"));
        assert!(!is_valid_date(""));
        assert!(!is_valid_date("not-a-date"));
    }

    #[test]
    fn test_is_valid_date_invalid_values() {
        assert!(!is_valid_date("2025-00-15"));
        assert!(!is_valid_date("2025-13-15"));
        assert!(!is_valid_date("2025-01-00"));
        assert!(!is_valid_date("2025-01-32"));
        assert!(!is_valid_date("1899-01-15"));
        assert!(!is_valid_date("2101-01-15"));
    }

    #[test]
    fn test_new_without_date() {
        let view = SettingsView::new(None);
        assert!(view.budget_start_date.is_none());
        assert!(!view.editing);
        assert!(view.input.is_empty());
        assert!(view.error_message.is_none());
    }

    #[test]
    fn test_new_with_date() {
        let view = SettingsView::new(Some("2025-01-01".to_string()));
        assert_eq!(view.budget_start_date, Some("2025-01-01".to_string()));
    }

    #[test]
    fn test_start_editing_populates_input() {
        let mut view = SettingsView::new(Some("2025-01-01".to_string()));
        view.start_editing();
        assert!(view.editing);
        assert_eq!(view.input, "2025-01-01");
    }

    #[test]
    fn test_start_editing_clears_error() {
        let mut view = SettingsView::new(None);
        view.error_message = Some("test error".to_string());
        view.start_editing();
        assert!(view.error_message.is_none());
    }

    #[test]
    fn test_cancel_editing() {
        let mut view = SettingsView::new(Some("2025-01-01".to_string()));
        view.start_editing();
        view.input = "2025-06-15".to_string();
        view.cancel_editing();
        assert!(!view.editing);
        assert!(view.input.is_empty());
        assert_eq!(view.budget_start_date, Some("2025-01-01".to_string()));
    }

    #[test]
    fn test_confirm_editing_valid_date() {
        let mut view = SettingsView::new(None);
        view.start_editing();
        view.input = "2025-06-15".to_string();
        let result = view.confirm_editing();
        assert_eq!(result, Some("2025-06-15".to_string()));
        assert_eq!(view.budget_start_date, Some("2025-06-15".to_string()));
        assert!(!view.editing);
        assert!(view.error_message.is_none());
    }

    #[test]
    fn test_confirm_editing_empty_clears_date() {
        let mut view = SettingsView::new(Some("2025-01-01".to_string()));
        view.start_editing();
        view.input.clear();
        let result = view.confirm_editing();
        assert_eq!(result, Some(String::new()));
        assert!(view.budget_start_date.is_none());
    }

    #[test]
    fn test_confirm_editing_invalid_date_shows_error() {
        let mut view = SettingsView::new(None);
        view.start_editing();
        view.input = "invalid".to_string();
        let result = view.confirm_editing();
        assert!(result.is_none());
        assert!(view.editing);
        assert!(view.error_message.is_some());
        assert!(view.budget_start_date.is_none());
    }

    #[test]
    fn test_confirm_editing_trims_whitespace() {
        let mut view = SettingsView::new(None);
        view.start_editing();
        view.input = "  2025-06-15  ".to_string();
        let result = view.confirm_editing();
        assert_eq!(result, Some("2025-06-15".to_string()));
    }

    #[test]
    fn test_push_pop_char() {
        let mut view = SettingsView::new(None);
        view.push_char('a');
        view.push_char('b');
        assert_eq!(view.input, "ab");
        view.pop_char();
        assert_eq!(view.input, "a");
    }

    #[test]
    fn test_clear_value() {
        let mut view = SettingsView::new(Some("2025-01-01".to_string()));
        let result = view.clear_value();
        assert_eq!(result, Some(String::new()));
        assert!(view.budget_start_date.is_none());
    }
}
