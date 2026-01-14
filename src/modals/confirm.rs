use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style, Stylize},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};

use crate::action::Action;
use crate::state::AppState;

use super::{Modal, ModalResult};

pub struct ConfirmModal {
    pub title: String,
    pub message: String,
    pub confirm_action: Action,
    selected: usize,
}

impl ConfirmModal {
    pub fn new(title: String, message: String, confirm_action: Action) -> Self {
        Self {
            title,
            message,
            confirm_action,
            selected: 0,
        }
    }
}

impl Modal for ConfirmModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => ModalResult::Close,
            KeyCode::Left | KeyCode::Char('h') => {
                self.selected = 0;
                ModalResult::Continue
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.selected = 1;
                ModalResult::Continue
            }
            KeyCode::Tab => {
                self.selected = 1 - self.selected;
                ModalResult::Continue
            }
            KeyCode::Enter => {
                if self.selected == 0 {
                    ModalResult::Action(self.confirm_action.clone())
                } else {
                    ModalResult::Close
                }
            }
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                ModalResult::Action(self.confirm_action.clone())
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let popup_width = 40.min(area.width.saturating_sub(4));
        let popup_height = 7.min(area.height.saturating_sub(4));

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Yellow))
            .title(format!(" {} ", self.title))
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let message_area = Rect {
            x: inner.x,
            y: inner.y,
            width: inner.width,
            height: 2,
        };
        frame.render_widget(
            Paragraph::new(self.message.as_str()),
            message_area,
        );

        let button_y = inner.y + 3;
        let yes_style = if self.selected == 0 {
            Style::new().fg(Color::Black).bg(Color::Green).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::Green)
        };
        let no_style = if self.selected == 1 {
            Style::new().fg(Color::Black).bg(Color::Red).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::Red)
        };

        let yes_x = inner.x + inner.width / 2 - 8;
        let no_x = inner.x + inner.width / 2 + 3;

        frame.render_widget(
            Paragraph::new(" Yes ").style(yes_style),
            Rect { x: yes_x, y: button_y, width: 5, height: 1 },
        );
        frame.render_widget(
            Paragraph::new(" No ").style(no_style),
            Rect { x: no_x, y: button_y, width: 4, height: 1 },
        );
    }

    fn help_text(&self) -> &'static str {
        " y: yes | n: no | Tab: switch | Enter: confirm | Esc: cancel"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{key, test_state};

    fn create_test_modal() -> ConfirmModal {
        ConfirmModal::new(
            "Delete".into(),
            "Are you sure?".into(),
            Action::DeleteSchedule,
        )
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = create_test_modal();
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_n_closes() {
        let mut modal = create_test_modal();
        let result = modal.handle_key(key(KeyCode::Char('n')), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_y_confirms() {
        let mut modal = create_test_modal();
        let result = modal.handle_key(key(KeyCode::Char('y')), &test_state());
        assert!(matches!(result, ModalResult::Action(Action::DeleteSchedule)));
    }

    #[test]
    fn test_enter_confirms_when_yes_selected() {
        let mut modal = create_test_modal();
        modal.selected = 0;
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Action(Action::DeleteSchedule)));
    }

    #[test]
    fn test_enter_closes_when_no_selected() {
        let mut modal = create_test_modal();
        modal.selected = 1;
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_tab_switches_selection() {
        let mut modal = create_test_modal();
        assert_eq!(modal.selected, 0);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.selected, 1);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.selected, 0);
    }

    #[test]
    fn test_left_right_navigation() {
        let mut modal = create_test_modal();
        modal.selected = 1;

        modal.handle_key(key(KeyCode::Left), &test_state());
        assert_eq!(modal.selected, 0);

        modal.handle_key(key(KeyCode::Right), &test_state());
        assert_eq!(modal.selected, 1);
    }

    #[test]
    fn test_h_l_navigation() {
        let mut modal = create_test_modal();
        modal.selected = 1;

        modal.handle_key(key(KeyCode::Char('h')), &test_state());
        assert_eq!(modal.selected, 0);

        modal.handle_key(key(KeyCode::Char('l')), &test_state());
        assert_eq!(modal.selected, 1);
    }

    #[test]
    fn test_uppercase_y_confirms() {
        let mut modal = create_test_modal();
        let result = modal.handle_key(key(KeyCode::Char('Y')), &test_state());
        assert!(matches!(result, ModalResult::Action(Action::DeleteSchedule)));
    }

    #[test]
    fn test_uppercase_n_closes() {
        let mut modal = create_test_modal();
        let result = modal.handle_key(key(KeyCode::Char('N')), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }
}
