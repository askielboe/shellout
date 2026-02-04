use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Paragraph,
};
use rust_decimal::Decimal;

use crate::action::Action;
use crate::models::Recurrence;
use crate::state::AppState;
use crate::utils::{display_width, is_valid_month, truncate};

use super::{Modal, ModalResult, render_popup_frame};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Amount,
    Date,
    Recurrence,
}

pub struct TargetEditorModal {
    pub category: String,
    pub amount_input: String,
    pub date_input: String,
    pub recurrence: Option<Recurrence>,
    field: Field,
}

/// Returns display names for target recurrence options (including "None" for one-time targets).
fn recurrence_options() -> Vec<Option<Recurrence>> {
    let mut options = vec![None];
    options.extend(Recurrence::target_options().into_iter().map(Some));
    options
}

fn recurrence_display(recurrence: Option<Recurrence>) -> &'static str {
    match recurrence {
        None => "One-time",
        Some(Recurrence::Monthly(_)) => "Monthly",
        Some(Recurrence::Bimonthly) => "Every 2 months",
        Some(Recurrence::Quarterly) => "Quarterly",
        Some(Recurrence::Semiannual) => "Every 6 months",
        Some(Recurrence::Yearly) => "Yearly",
        _ => "One-time",
    }
}

impl TargetEditorModal {
    pub fn new(
        category: String,
        existing_amount: Option<Decimal>,
        existing_date: Option<&str>,
        existing_recurrence: Option<Recurrence>,
    ) -> Self {
        Self {
            category,
            amount_input: existing_amount
                .map(|a| format!("{:.2}", a))
                .unwrap_or_default(),
            date_input: existing_date.unwrap_or("").to_string(),
            recurrence: existing_recurrence,
            field: Field::Amount,
        }
    }

    fn next_field(&mut self) {
        self.field = match self.field {
            Field::Amount => Field::Date,
            Field::Date => Field::Recurrence,
            Field::Recurrence => Field::Amount,
        };
    }

    fn previous_field(&mut self) {
        self.field = match self.field {
            Field::Amount => Field::Recurrence,
            Field::Date => Field::Amount,
            Field::Recurrence => Field::Date,
        };
    }

    fn current_input(&mut self) -> Option<&mut String> {
        match self.field {
            Field::Amount => Some(&mut self.amount_input),
            Field::Date => Some(&mut self.date_input),
            Field::Recurrence => None,
        }
    }

    fn parsed_amount(&self) -> Option<Decimal> {
        self.amount_input.parse().ok()
    }

    fn cycle_recurrence(&mut self, forward: bool) {
        let options = recurrence_options();
        let current_idx = options
            .iter()
            .position(|r| *r == self.recurrence)
            .unwrap_or(0);

        let new_idx = if forward {
            (current_idx + 1) % options.len()
        } else {
            (current_idx + options.len() - 1) % options.len()
        };

        self.recurrence = options[new_idx];
    }

    fn is_valid(&self) -> bool {
        if let Some(amount) = self.parsed_amount() {
            if amount == Decimal::ZERO {
                return false;
            }
            // For one-time targets, date is required
            // For recurring targets, date is optional (acts as end date)
            if self.recurrence.is_none() {
                return is_valid_month(&self.date_input);
            }
            // For recurring targets, date can be empty or valid
            self.date_input.is_empty() || is_valid_month(&self.date_input)
        } else {
            false
        }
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
            KeyCode::Down | KeyCode::Char('j') if self.field == Field::Recurrence => {
                self.cycle_recurrence(true);
                ModalResult::Continue
            }
            KeyCode::Up | KeyCode::Char('k') if self.field == Field::Recurrence => {
                self.cycle_recurrence(false);
                ModalResult::Continue
            }
            KeyCode::Enter => {
                if self.amount_input.is_empty() {
                    ModalResult::Action(Action::DeleteTarget(self.category.clone()))
                } else if let Some(amount) = self.parsed_amount() {
                    if amount == Decimal::ZERO {
                        ModalResult::Action(Action::DeleteTarget(self.category.clone()))
                    } else if self.is_valid() {
                        ModalResult::Action(Action::SetTarget(
                            self.category.clone(),
                            amount,
                            self.date_input.clone(),
                            self.recurrence,
                        ))
                    } else {
                        ModalResult::Continue
                    }
                } else {
                    ModalResult::Continue
                }
            }
            KeyCode::Backspace => {
                if let Some(input) = self.current_input() {
                    input.pop();
                }
                ModalResult::Continue
            }
            KeyCode::Char(c) => {
                let valid = match self.field {
                    Field::Amount => c.is_ascii_digit() || c == '.' || c == '-',
                    Field::Date => c.is_ascii_digit() || c == '-',
                    Field::Recurrence => false,
                };
                if valid {
                    if let Some(input) = self.current_input() {
                        input.push(c);
                    }
                }
                ModalResult::Continue
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let display_name = if self.category.is_empty() {
            "Uncategorized"
        } else {
            &self.category
        };
        let title = format!(" Target: {} ", truncate(display_name, 20));
        let inner = render_popup_frame(frame, area, 40, 12, &title, Color::Cyan);

        // Date hint changes based on recurrence
        let date_hint = if self.recurrence.is_some() {
            "End date (YYYY-MM, optional):"
        } else {
            "Target date (YYYY-MM):"
        };

        let fields: [(&str, String, Field); 3] = [
            ("Amount:", self.amount_input.clone(), Field::Amount),
            (date_hint, self.date_input.clone(), Field::Date),
            (
                "Recurrence:",
                recurrence_display(self.recurrence).to_string(),
                Field::Recurrence,
            ),
        ];

        for (i, (label, value, field)) in fields.iter().enumerate() {
            let is_selected = self.field == *field;
            let y = inner.y + i as u16 * 3;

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
                Rect {
                    x: inner.x + 1,
                    y,
                    width: inner.width - 2,
                    height: 1,
                },
            );

            if y + 1 < inner.y + inner.height {
                let value_display = if *field == Field::Recurrence {
                    format!(" {} ", value)
                } else {
                    format!(" {} ", value)
                };

                let value_style = if is_selected {
                    Style::new().fg(Color::White).bg(Color::DarkGray)
                } else {
                    Style::new().fg(Color::Gray)
                };

                frame.render_widget(
                    Paragraph::new(value_display.clone()).style(value_style),
                    Rect {
                        x: inner.x + 1,
                        y: y + 1,
                        width: inner.width - 2,
                        height: 1,
                    },
                );

                // Show cursor for text input fields, hint for recurrence picker
                if is_selected {
                    if *field == Field::Recurrence {
                        // Show hint for picker navigation
                        if y + 2 < inner.y + inner.height {
                            frame.render_widget(
                                Paragraph::new(" ↑/↓ or j/k to change")
                                    .style(Style::new().fg(Color::DarkGray)),
                                Rect {
                                    x: inner.x + 1,
                                    y: y + 2,
                                    width: inner.width - 2,
                                    height: 1,
                                },
                            );
                        }
                    } else {
                        let cursor_x = inner.x + 2 + display_width(value) as u16;
                        frame.set_cursor_position((cursor_x, y + 1));
                    }
                }
            }
        }
    }

    fn help_text(&self) -> &'static str {
        " Tab: switch field | ↑/↓: change recurrence | Enter: save | Clear amount to delete | Esc: cancel"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{key, test_state};
    use rust_decimal_macros::dec;

    #[test]
    fn test_new_empty() {
        let modal = TargetEditorModal::new("Food".into(), None, None, None);
        assert_eq!(modal.category, "Food");
        assert_eq!(modal.amount_input, "");
        assert_eq!(modal.date_input, "");
        assert!(modal.recurrence.is_none());
    }

    #[test]
    fn test_new_with_existing() {
        let modal = TargetEditorModal::new("Food".into(), Some(dec!(1200)), Some("2025-12"), None);
        assert_eq!(modal.amount_input, "1200.00");
        assert_eq!(modal.date_input, "2025-12");
    }

    #[test]
    fn test_new_with_recurrence() {
        let modal = TargetEditorModal::new(
            "Food".into(),
            Some(dec!(100)),
            None,
            Some(Recurrence::Monthly(1)),
        );
        assert_eq!(modal.amount_input, "100.00");
        assert_eq!(modal.date_input, "");
        assert!(matches!(modal.recurrence, Some(Recurrence::Monthly(_))));
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_tab_switches_field() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        assert_eq!(modal.field, Field::Amount);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field, Field::Date);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field, Field::Recurrence);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field, Field::Amount);
    }

    #[test]
    fn test_backtab_switches_field() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.handle_key(key(KeyCode::BackTab), &test_state());
        assert_eq!(modal.field, Field::Recurrence);
    }

    #[test]
    fn test_typing_amount() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.handle_key(key(KeyCode::Char('1')), &test_state());
        modal.handle_key(key(KeyCode::Char('2')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        assert_eq!(modal.amount_input, "1200");
    }

    #[test]
    fn test_typing_date() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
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
        let mut modal = TargetEditorModal::new("Food".into(), Some(dec!(1200)), None, None);
        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.amount_input, "1200.0");
    }

    #[test]
    fn test_enter_saves_onetime_target() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.amount_input = "1200".into();
        modal.date_input = "2025-12".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetTarget(cat, amount, date, recurrence)) => {
                assert_eq!(cat, "Food");
                assert_eq!(amount, dec!(1200));
                assert_eq!(date, "2025-12");
                assert!(recurrence.is_none());
            }
            _ => panic!("Expected SetTarget action"),
        }
    }

    #[test]
    fn test_enter_saves_recurring_target_without_date() {
        let mut modal =
            TargetEditorModal::new("Food".into(), None, None, Some(Recurrence::Monthly(1)));
        modal.amount_input = "100".into();
        modal.date_input = "".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetTarget(cat, amount, date, recurrence)) => {
                assert_eq!(cat, "Food");
                assert_eq!(amount, dec!(100));
                assert_eq!(date, "");
                assert!(matches!(recurrence, Some(Recurrence::Monthly(_))));
            }
            _ => panic!("Expected SetTarget action"),
        }
    }

    #[test]
    fn test_enter_saves_recurring_target_with_end_date() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, Some(Recurrence::Yearly));
        modal.amount_input = "1200".into();
        modal.date_input = "2030-01".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetTarget(cat, amount, date, recurrence)) => {
                assert_eq!(cat, "Food");
                assert_eq!(amount, dec!(1200));
                assert_eq!(date, "2030-01");
                assert_eq!(recurrence, Some(Recurrence::Yearly));
            }
            _ => panic!("Expected SetTarget action"),
        }
    }

    #[test]
    fn test_enter_with_empty_amount_deletes() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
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
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.amount_input = "0".into();
        modal.date_input = "2025-12".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::DeleteTarget(_))
        ));
    }

    #[test]
    fn test_enter_continues_without_date_for_onetime() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.amount_input = "1200".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Continue));
    }

    #[test]
    fn test_rejects_invalid_chars() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.handle_key(key(KeyCode::Char('a')), &test_state());
        assert_eq!(modal.amount_input, "");

        modal.handle_key(key(KeyCode::Tab), &test_state());
        modal.handle_key(key(KeyCode::Char('a')), &test_state());
        assert_eq!(modal.date_input, "");
    }

    #[test]
    fn test_enter_rejects_invalid_month() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.amount_input = "1200".into();
        modal.date_input = "2025-99".into(); // invalid month

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Continue));
    }

    #[test]
    fn test_enter_rejects_short_date() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.amount_input = "1200".into();
        modal.date_input = "2025".into(); // too short

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Continue));
    }

    #[test]
    fn test_cycle_recurrence_forward() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.field = Field::Recurrence;

        assert!(modal.recurrence.is_none());
        modal.handle_key(key(KeyCode::Down), &test_state());
        assert!(matches!(modal.recurrence, Some(Recurrence::Monthly(_))));
        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.recurrence, Some(Recurrence::Bimonthly));
        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.recurrence, Some(Recurrence::Quarterly));
        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.recurrence, Some(Recurrence::Semiannual));
        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.recurrence, Some(Recurrence::Yearly));
        modal.handle_key(key(KeyCode::Down), &test_state());
        assert!(modal.recurrence.is_none()); // wraps around
    }

    #[test]
    fn test_cycle_recurrence_backward() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.field = Field::Recurrence;

        assert!(modal.recurrence.is_none());
        modal.handle_key(key(KeyCode::Up), &test_state());
        assert_eq!(modal.recurrence, Some(Recurrence::Yearly));
        modal.handle_key(key(KeyCode::Up), &test_state());
        assert_eq!(modal.recurrence, Some(Recurrence::Semiannual));
    }

    #[test]
    fn test_j_k_navigation_in_recurrence() {
        let mut modal = TargetEditorModal::new("Food".into(), None, None, None);
        modal.field = Field::Recurrence;

        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert!(matches!(modal.recurrence, Some(Recurrence::Monthly(_))));
        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert!(modal.recurrence.is_none());
    }
}
