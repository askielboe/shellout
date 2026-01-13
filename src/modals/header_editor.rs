use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::Rect,
    style::{Color, Style, Stylize},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};

use crate::action::Action;
use crate::input::TextInput;
use crate::state::AppState;

use super::{Modal, ModalResult};

pub struct HeaderEditorModal {
    pub input: TextInput,
}

impl HeaderEditorModal {
    pub fn new() -> Self {
        Self {
            input: TextInput::new(),
        }
    }
}

impl Modal for HeaderEditorModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Enter => {
                if self.input.text.is_empty() {
                    ModalResult::Close
                } else {
                    ModalResult::Action(Action::ApplyCategory(self.input.text.clone()))
                }
            }
            _ => {
                self.input.handle_key(key.code);
                ModalResult::Continue
            }
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let popup_width = 40.min(area.width.saturating_sub(4));
        let popup_height = 5;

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
            .title(" New Header ")
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let input_text = Paragraph::new(format!("= {} =", self.input.text))
            .style(Style::new().bold().fg(Color::Yellow));
        frame.render_widget(input_text, Rect { y: inner.y + 1, height: 1, ..inner });

        let cursor_x = inner.x + 2 + self.input.cursor_pos as u16;
        let cursor_y = inner.y + 1;
        frame.set_cursor_position((cursor_x, cursor_y));
    }

    fn help_text(&self) -> &'static str {
        " Type header name | Enter: add | Esc: cancel"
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
    fn test_new_creates_empty_input() {
        let modal = HeaderEditorModal::new();
        assert!(modal.input.text.is_empty());
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = HeaderEditorModal::new();
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_enter_with_empty_closes() {
        let mut modal = HeaderEditorModal::new();
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_enter_with_text_applies() {
        let mut modal = HeaderEditorModal::new();
        modal.input.text = "Income".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::ApplyCategory(name)) => assert_eq!(name, "Income"),
            _ => panic!("Expected ApplyCategory action"),
        }
    }

    #[test]
    fn test_typing_updates_input() {
        let mut modal = HeaderEditorModal::new();
        modal.handle_key(key(KeyCode::Char('T')), &test_state());
        modal.handle_key(key(KeyCode::Char('e')), &test_state());
        modal.handle_key(key(KeyCode::Char('s')), &test_state());
        modal.handle_key(key(KeyCode::Char('t')), &test_state());

        assert_eq!(modal.input.text, "Test");
    }

    #[test]
    fn test_backspace_removes_char() {
        let mut modal = HeaderEditorModal::new();
        modal.input.text = "Test".into();
        modal.input.cursor_pos = 4;

        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.input.text, "Tes");
    }
}
