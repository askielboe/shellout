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
