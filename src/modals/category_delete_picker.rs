use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Paragraph,
    Frame,
};

use crate::action::Action;
use crate::state::AppState;

use super::{render_popup_frame, Modal, ModalResult};

const OPTIONS: [&str; 2] = [
    "Reassign to another category",
    "Unassign from all transactions",
];

pub struct CategoryDeletePickerModal {
    category: String,
    selected: usize,
}

impl CategoryDeletePickerModal {
    pub fn new(category: String) -> Self {
        Self {
            category,
            selected: 0,
        }
    }
}

impl Modal for CategoryDeletePickerModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected > 0 {
                    self.selected -= 1;
                }
                ModalResult::Continue
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selected < OPTIONS.len() - 1 {
                    self.selected += 1;
                }
                ModalResult::Continue
            }
            KeyCode::Char('1') => {
                ModalResult::Action(Action::OpenCategoryPickerForReassign(self.category.clone()))
            }
            KeyCode::Char('2') => {
                ModalResult::Action(Action::DeleteCategoryUnassign(self.category.clone()))
            }
            KeyCode::Enter => {
                if self.selected == 0 {
                    ModalResult::Action(Action::OpenCategoryPickerForReassign(self.category.clone()))
                } else {
                    ModalResult::Action(Action::DeleteCategoryUnassign(self.category.clone()))
                }
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let title = format!(" Delete \"{}\" ", self.category);
        let inner = render_popup_frame(frame, area, 40, 6, &title, Color::Red);

        for (i, label) in OPTIONS.iter().enumerate() {
            let style = if i == self.selected {
                Style::new()
                    .fg(Color::Black)
                    .bg(Color::Red)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(Color::White)
            };

            let text = format!(" {}. {} ", i + 1, label);
            frame.render_widget(
                Paragraph::new(text).style(style),
                Rect {
                    x: inner.x,
                    y: inner.y + i as u16,
                    width: inner.width,
                    height: 1,
                },
            );
        }
    }

    fn help_text(&self) -> &'static str {
        " j/k: select | 1-2: quick select | Enter: confirm | Esc: cancel"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{key, test_state};

    #[test]
    fn test_new_starts_at_first_option() {
        let modal = CategoryDeletePickerModal::new("Test".to_string());
        assert_eq!(modal.selected, 0);
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = CategoryDeletePickerModal::new("Test".to_string());
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_j_moves_down() {
        let mut modal = CategoryDeletePickerModal::new("Test".to_string());
        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert_eq!(modal.selected, 1);
    }

    #[test]
    fn test_k_moves_up() {
        let mut modal = CategoryDeletePickerModal::new("Test".to_string());
        modal.selected = 1;
        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert_eq!(modal.selected, 0);
    }

    #[test]
    fn test_k_at_top_stays_at_zero() {
        let mut modal = CategoryDeletePickerModal::new("Test".to_string());
        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert_eq!(modal.selected, 0);
    }

    #[test]
    fn test_j_at_bottom_stays_at_last() {
        let mut modal = CategoryDeletePickerModal::new("Test".to_string());
        modal.selected = 1;
        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert_eq!(modal.selected, 1);
    }

    #[test]
    fn test_enter_returns_reassign_action_when_first_selected() {
        let mut modal = CategoryDeletePickerModal::new("Groceries".to_string());
        modal.selected = 0;
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::OpenCategoryPickerForReassign(cat)) if cat == "Groceries"
        ));
    }

    #[test]
    fn test_enter_returns_unassign_action_when_second_selected() {
        let mut modal = CategoryDeletePickerModal::new("Groceries".to_string());
        modal.selected = 1;
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::DeleteCategoryUnassign(cat)) if cat == "Groceries"
        ));
    }

    #[test]
    fn test_number_keys_quick_select() {
        let mut modal = CategoryDeletePickerModal::new("Food".to_string());

        let result = modal.handle_key(key(KeyCode::Char('1')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::OpenCategoryPickerForReassign(cat)) if cat == "Food"
        ));

        let result = modal.handle_key(key(KeyCode::Char('2')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::DeleteCategoryUnassign(cat)) if cat == "Food"
        ));
    }
}
