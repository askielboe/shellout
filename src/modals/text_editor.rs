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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextEditorKind {
    Header,
    Category,
}

pub struct TextEditorModal {
    pub input: TextInput,
    pub kind: TextEditorKind,
}

impl TextEditorModal {
    pub fn new(kind: TextEditorKind) -> Self {
        Self {
            input: TextInput::new(),
            kind,
        }
    }

    fn title(&self) -> &'static str {
        match self.kind {
            TextEditorKind::Header => " New Header ",
            TextEditorKind::Category => " New Category ",
        }
    }

    fn cursor_offset(&self) -> u16 {
        match self.kind {
            TextEditorKind::Header => 2,
            TextEditorKind::Category => 0,
        }
    }
}

impl Modal for TextEditorModal {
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
            .title(self.title())
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let (text, style) = match self.kind {
            TextEditorKind::Header => (
                format!("= {} =", self.input.text),
                Style::new().bold().fg(Color::Yellow),
            ),
            TextEditorKind::Category => (
                self.input.text.clone(),
                Style::new().fg(Color::White),
            ),
        };

        let input_text = Paragraph::new(text).style(style);
        frame.render_widget(input_text, Rect { y: inner.y + 1, height: 1, ..inner });

        let cursor_x = inner.x + self.cursor_offset() + self.input.cursor_display_offset() as u16;
        let cursor_y = inner.y + 1;
        frame.set_cursor_position((cursor_x, cursor_y));
    }

    fn help_text(&self) -> &'static str {
        match self.kind {
            TextEditorKind::Header => " Type header name | Enter: add | Esc: cancel",
            TextEditorKind::Category => " Type category name | Enter: add | Esc: cancel",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{key, test_state};

    #[test]
    fn test_new_creates_empty_input() {
        let modal = TextEditorModal::new(TextEditorKind::Category);
        assert!(modal.input.text.is_empty());
        assert_eq!(modal.kind, TextEditorKind::Category);
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = TextEditorModal::new(TextEditorKind::Category);
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_enter_with_empty_closes() {
        let mut modal = TextEditorModal::new(TextEditorKind::Header);
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_enter_with_text_applies() {
        let mut modal = TextEditorModal::new(TextEditorKind::Category);
        modal.input.text = "Groceries".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::ApplyCategory(name)) => assert_eq!(name, "Groceries"),
            _ => panic!("Expected ApplyCategory action"),
        }
    }

    #[test]
    fn test_typing_updates_input() {
        let mut modal = TextEditorModal::new(TextEditorKind::Header);
        modal.handle_key(key(KeyCode::Char('T')), &test_state());
        modal.handle_key(key(KeyCode::Char('e')), &test_state());
        modal.handle_key(key(KeyCode::Char('s')), &test_state());
        modal.handle_key(key(KeyCode::Char('t')), &test_state());

        assert_eq!(modal.input.text, "Test");
    }

    #[test]
    fn test_backspace_removes_char() {
        let mut modal = TextEditorModal::new(TextEditorKind::Category);
        modal.input.text = "Test".into();
        modal.input.cursor_pos = 4;

        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.input.text, "Tes");
    }

    #[test]
    fn test_header_kind_properties() {
        let modal = TextEditorModal::new(TextEditorKind::Header);
        assert_eq!(modal.title(), " New Header ");
        assert_eq!(modal.cursor_offset(), 2);
        assert_eq!(modal.help_text(), " Type header name | Enter: add | Esc: cancel");
    }

    #[test]
    fn test_category_kind_properties() {
        let modal = TextEditorModal::new(TextEditorKind::Category);
        assert_eq!(modal.title(), " New Category ");
        assert_eq!(modal.cursor_offset(), 0);
        assert_eq!(modal.help_text(), " Type category name | Enter: add | Esc: cancel");
    }
}
