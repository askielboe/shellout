use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Paragraph,
    Frame,
};

use crate::action::{Action, BulkBudgetOption};
use crate::state::AppState;

use super::{render_popup_frame, Modal, ModalResult};

const OPTIONS: [(&str, BulkBudgetOption); 4] = [
    ("Assigned Last Month", BulkBudgetOption::AssignedLastMonth),
    ("Average Assigned", BulkBudgetOption::AverageAssigned),
    ("Needed", BulkBudgetOption::Needed),
    ("Net", BulkBudgetOption::Net),
];

#[derive(Default)]
pub struct BulkBudgetPickerModal {
    selected: usize,
}

impl BulkBudgetPickerModal {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Modal for BulkBudgetPickerModal {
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
                ModalResult::Action(Action::ApplyBulkBudget(OPTIONS[0].1))
            }
            KeyCode::Char('2') => {
                ModalResult::Action(Action::ApplyBulkBudget(OPTIONS[1].1))
            }
            KeyCode::Char('3') => {
                ModalResult::Action(Action::ApplyBulkBudget(OPTIONS[2].1))
            }
            KeyCode::Char('4') => {
                ModalResult::Action(Action::ApplyBulkBudget(OPTIONS[3].1))
            }
            KeyCode::Enter => {
                ModalResult::Action(Action::ApplyBulkBudget(OPTIONS[self.selected].1))
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let inner = render_popup_frame(frame, area, 32, 8, " Bulk Budget ", Color::Green);

        for (i, (label, _)) in OPTIONS.iter().enumerate() {
            let style = if i == self.selected {
                Style::new()
                    .fg(Color::Black)
                    .bg(Color::Green)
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
        " j/k: select | 1-4: quick select | Enter: confirm | Esc: cancel"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{key, test_state};

    #[test]
    fn test_new_starts_at_first_option() {
        let modal = BulkBudgetPickerModal::new();
        assert_eq!(modal.selected, 0);
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = BulkBudgetPickerModal::new();
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_j_moves_down() {
        let mut modal = BulkBudgetPickerModal::new();
        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert_eq!(modal.selected, 1);
    }

    #[test]
    fn test_k_moves_up() {
        let mut modal = BulkBudgetPickerModal::new();
        modal.selected = 1;
        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert_eq!(modal.selected, 0);
    }

    #[test]
    fn test_k_at_top_stays_at_zero() {
        let mut modal = BulkBudgetPickerModal::new();
        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert_eq!(modal.selected, 0);
    }

    #[test]
    fn test_j_at_bottom_stays_at_last() {
        let mut modal = BulkBudgetPickerModal::new();
        modal.selected = 3;
        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert_eq!(modal.selected, 3);
    }

    #[test]
    fn test_enter_returns_selected_action() {
        let mut modal = BulkBudgetPickerModal::new();
        modal.selected = 1;
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AverageAssigned))
        ));
    }

    #[test]
    fn test_number_keys_quick_select() {
        let mut modal = BulkBudgetPickerModal::new();

        let result = modal.handle_key(key(KeyCode::Char('1')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AssignedLastMonth))
        ));

        let result = modal.handle_key(key(KeyCode::Char('2')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AverageAssigned))
        ));

        let result = modal.handle_key(key(KeyCode::Char('3')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::Needed))
        ));

        let result = modal.handle_key(key(KeyCode::Char('4')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::Net))
        ));
    }

    #[test]
    fn test_up_down_navigation() {
        let mut modal = BulkBudgetPickerModal::new();

        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.selected, 1);

        modal.handle_key(key(KeyCode::Up), &test_state());
        assert_eq!(modal.selected, 0);
    }
}
