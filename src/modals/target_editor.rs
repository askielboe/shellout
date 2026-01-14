use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style, Stylize},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};
use rust_decimal::Decimal;

use crate::action::Action;
use crate::state::AppState;
use crate::test_utils::is_valid_month;
use crate::utils::{display_width, truncate};

use super::{Modal, ModalResult};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Amount,
    Date,
}

pub struct TargetEditorModal {
    pub category: String,
    pub amount_input: String,
    pub date_input: String,
    field: Field,
}

impl TargetEditorModal {
    pub fn new(category: String, existing_amount: Option<Decimal>, existing_date: Option<&str>) -> Self {
        Self {
            category,
            amount_input: existing_amount.map(|a| format!("{:.2}", a)).unwrap_or_default(),
            date_input: existing_date.unwrap_or("").to_string(),
            field: Field::Amount,
        }
    }

    fn next_field(&mut self) {
        self.field = match self.field {
            Field::Amount => Field::Date,
            Field::Date => Field::Amount,
        };
    }

    fn previous_field(&mut self) {
        self.next_field();
    }

    fn current_input(&mut self) -> &mut String {
        match self.field {
            Field::Amount => &mut self.amount_input,
            Field::Date => &mut self.date_input,
        }
    }

    fn parsed_amount(&self) -> Option<Decimal> {
        self.amount_input.parse().ok()
    }
}

impl Modal for TargetEditorModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Tab => {
                self.next_field();
                ModalResult::Continue
            }
            KeyCode::BackTab => {
                self.previous_field();
                ModalResult::Continue
            }
            KeyCode::Enter => {
                if self.amount_input.is_empty() {
                    ModalResult::Action(Action::DeleteTarget(self.category.clone()))
                } else if let Some(amount) = self.parsed_amount() {
                    if amount == Decimal::ZERO {
                        ModalResult::Action(Action::DeleteTarget(self.category.clone()))
                    } else if is_valid_month(&self.date_input) {
                        ModalResult::Action(Action::SetTarget(
                            self.category.clone(),
                            amount,
                            self.date_input.clone(),
                        ))
                    } else {
                        ModalResult::Continue
                    }
                } else {
                    ModalResult::Continue
                }
            }
            KeyCode::Backspace => {
                self.current_input().pop();
                ModalResult::Continue
            }
            KeyCode::Char(c) => {
                let valid = match self.field {
                    Field::Amount => c.is_ascii_digit() || c == '.' || c == '-',
                    Field::Date => c.is_ascii_digit() || c == '-',
                };
                if valid {
                    self.current_input().push(c);
                }
                ModalResult::Continue
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let popup_width = 40.min(area.width.saturating_sub(4));
        let popup_height = 8.min(area.height.saturating_sub(4));

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let display_name = if self.category.is_empty() {
            "Uncategorized"
        } else {
            &self.category
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(format!(" Target: {} ", truncate(display_name, 20)))
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let fields = [
            ("Amount:", &self.amount_input, Field::Amount),
            ("Date (YYYY-MM):", &self.date_input, Field::Date),
        ];

        for (i, (label, value, field)) in fields.iter().enumerate() {
            let is_selected = self.field == *field;
            let y = inner.y + i as u16 * 2;

            if y >= inner.y + inner.height {
                continue;
            }

            let label_style = if is_selected {
                Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };

            frame.render_widget(
                Paragraph::new(*label).style(label_style),
                Rect { x: inner.x + 1, y, width: inner.width - 2, height: 1 },
            );

            if y + 1 < inner.y + inner.height {
                let value_display = format!(" {} ", value);
                let value_style = if is_selected {
                    Style::new().fg(Color::White).bg(Color::DarkGray)
                } else {
                    Style::new().fg(Color::Gray)
                };

                frame.render_widget(
                    Paragraph::new(value_display).style(value_style),
                    Rect { x: inner.x + 1, y: y + 1, width: inner.width - 2, height: 1 },
                );

                if is_selected {
                    let cursor_x = inner.x + 2 + display_width(value) as u16;
                    frame.set_cursor_position((cursor_x, y + 1));
                }
            }
        }
    }

    fn help_text(&self) -> &'static str {
        " Tab: switch field | Enter: save | Clear amount to delete | Esc: cancel"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{key, test_state};
    use rust_decimal_macros::dec;

    #[test]
    fn test_new_empty() {
        let modal = TargetEditorModal::new("Food".into(), None, None);
        assert_eq!(modal.category, "Food");
        assert_eq!(modal.amount_input, "");
        assert_eq!(modal.date_input, "");
    }

    #[test]
    fn test_new_with_existing() {
        let modal = TargetEditorModal::new("Food".into(), Some(dec!(1200)), Some("2025-12"));
        assert_eq!(modal.amount_input, "1200.00");
        assert_eq!(modal.date_input, "2025-12");
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_tab_switches_field() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        assert_eq!(modal.field, Field::Amount);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field, Field::Date);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field, Field::Amount);
    }

    #[test]
    fn test_backtab_switches_field() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        modal.handle_key(key(KeyCode::BackTab), &test_state());
        assert_eq!(modal.field, Field::Date);
    }

    #[test]
    fn test_typing_amount() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        modal.handle_key(key(KeyCode::Char('1')), &test_state());
        modal.handle_key(key(KeyCode::Char('2')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        assert_eq!(modal.amount_input, "1200");
    }

    #[test]
    fn test_typing_date() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        modal.handle_key(key(KeyCode::Tab), &test_state());
        modal.handle_key(key(KeyCode::Char('2')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        modal.handle_key(key(KeyCode::Char('2')), &test_state());
        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        modal.handle_key(key(KeyCode::Char('-')), &test_state());
        modal.handle_key(key(KeyCode::Char('1')), &test_state());
        modal.handle_key(key(KeyCode::Char('2')), &test_state());
        assert_eq!(modal.date_input, "2025-12");
    }

    #[test]
    fn test_backspace() {
        let mut modal = TargetEditorModal::new("Food".into(), Some(dec!(1200)), None);
        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.amount_input, "1200.0");
    }

    #[test]
    fn test_enter_saves_target() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        modal.amount_input = "1200".into();
        modal.date_input = "2025-12".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetTarget(cat, amount, date)) => {
                assert_eq!(cat, "Food");
                assert_eq!(amount, dec!(1200));
                assert_eq!(date, "2025-12");
            }
            _ => panic!("Expected SetTarget action"),
        }
    }

    #[test]
    fn test_enter_with_empty_amount_deletes() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::DeleteTarget(cat)) => {
                assert_eq!(cat, "Food");
            }
            _ => panic!("Expected DeleteTarget action"),
        }
    }

    #[test]
    fn test_enter_with_zero_amount_deletes() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        modal.amount_input = "0".into();
        modal.date_input = "2025-12".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Action(Action::DeleteTarget(_))));
    }

    #[test]
    fn test_enter_continues_without_date() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        modal.amount_input = "1200".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Continue));
    }

    #[test]
    fn test_rejects_invalid_chars() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        modal.handle_key(key(KeyCode::Char('a')), &test_state());
        assert_eq!(modal.amount_input, "");

        modal.handle_key(key(KeyCode::Tab), &test_state());
        modal.handle_key(key(KeyCode::Char('a')), &test_state());
        assert_eq!(modal.date_input, "");
    }

    #[test]
    fn test_enter_rejects_invalid_month() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        modal.amount_input = "1200".into();
        modal.date_input = "2025-99".into(); // invalid month

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Continue));
    }

    #[test]
    fn test_enter_rejects_short_date() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None);
        modal.amount_input = "1200".into();
        modal.date_input = "2025".into(); // too short

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Continue));
    }
}
