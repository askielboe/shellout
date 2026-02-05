use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Paragraph,
};
use rust_decimal::Decimal;

use crate::action::Action;
use crate::state::AppState;
use crate::utils::{display_width, truncate};

use super::{Modal, ModalResult, render_popup_frame};

pub enum BudgetOption {
    Clear,
    Needed(Decimal),
    LastMonth(Decimal),
    Avg12Mo(Decimal),
    Manual,
}

impl BudgetOption {
    fn label(&self) -> &'static str {
        match self {
            BudgetOption::Clear => "Clear",
            BudgetOption::Needed(_) => "Needed",
            BudgetOption::LastMonth(_) => "Last month",
            BudgetOption::Avg12Mo(_) => "Avg (12mo)",
            BudgetOption::Manual => "Manual",
        }
    }

    fn value(&self) -> Option<Decimal> {
        match self {
            BudgetOption::Clear => Some(Decimal::ZERO),
            BudgetOption::Needed(v) => Some(*v),
            BudgetOption::LastMonth(v) => Some(*v),
            BudgetOption::Avg12Mo(v) => Some(*v),
            BudgetOption::Manual => None,
        }
    }
}

pub struct BudgetEditorModal {
    pub category: String,
    pub options: Vec<BudgetOption>,
    pub selected: usize,
    pub manual_input: String,
    pub current_budget: Decimal,
}

impl BudgetEditorModal {
    pub fn new(
        category: String,
        needed: Option<Decimal>,
        last_month: Option<Decimal>,
        avg_12: Decimal,
        current_budget: Option<Decimal>,
    ) -> Self {
        let mut options = Vec::new();
        if let Some(n) = needed {
            options.push(BudgetOption::Needed(n));
        }
        if let Some(lm) = last_month {
            options.push(BudgetOption::LastMonth(lm));
        }
        options.push(BudgetOption::Avg12Mo(avg_12));
        options.push(BudgetOption::Manual);
        options.push(BudgetOption::Clear);
        Self {
            category,
            options,
            selected: 0,
            manual_input: String::new(),
            current_budget: current_budget.unwrap_or(Decimal::ZERO),
        }
    }

    fn next(&mut self) {
        if self.selected + 1 < self.options.len() {
            self.selected += 1;
        }
    }

    fn previous(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    fn selected_value(&self) -> Option<Decimal> {
        match &self.options[self.selected] {
            BudgetOption::Manual => {
                if let Some(rest) = self.manual_input.strip_prefix('+') {
                    rest.parse::<Decimal>()
                        .ok()
                        .map(|v| self.current_budget + v)
                } else if let Some(rest) = self.manual_input.strip_prefix('-') {
                    rest.parse::<Decimal>()
                        .ok()
                        .map(|v| self.current_budget - v)
                } else {
                    self.manual_input.parse().ok()
                }
            }
            opt => opt.value(),
        }
    }

    fn is_manual_selected(&self) -> bool {
        matches!(self.options[self.selected], BudgetOption::Manual)
    }
}

impl Modal for BudgetEditorModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Down | KeyCode::Char('j') => {
                self.next();
                ModalResult::Continue
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.previous();
                ModalResult::Continue
            }
            KeyCode::Enter => {
                if matches!(self.options[self.selected], BudgetOption::Clear) {
                    ModalResult::Action(Action::ClearBudget(self.category.clone()))
                } else if let Some(amount) = self.selected_value() {
                    ModalResult::Action(Action::SetBudget(self.category.clone(), amount))
                } else {
                    ModalResult::Continue
                }
            }
            KeyCode::Backspace if self.is_manual_selected() => {
                self.manual_input.pop();
                ModalResult::Continue
            }
            KeyCode::Char(c) if c.is_ascii_digit() || c == '.' || c == '-' || c == '+' => {
                self.selected = self.options.len() - 2;
                self.manual_input.push(c);
                ModalResult::Continue
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let popup_height = (self.options.len() as u16 + 3).min(area.height.saturating_sub(4));
        let display_name = if self.category.is_empty() {
            "Uncategorized"
        } else {
            &self.category
        };
        let title = format!(" {} ", truncate(display_name, 24));
        let inner = render_popup_frame(frame, area, 36, popup_height, &title, Color::Cyan);

        for (i, opt) in self.options.iter().enumerate() {
            let is_selected = i == self.selected;
            let prefix = if is_selected { "▶ " } else { "  " };

            let line = match opt {
                BudgetOption::Clear => {
                    format!("{}{}", prefix, opt.label())
                }
                BudgetOption::Manual => {
                    let input_display = if self.manual_input.is_empty() {
                        "".to_string()
                    } else {
                        self.manual_input.clone()
                    };
                    format!("{}{:<12} {}", prefix, opt.label(), input_display)
                }
                _ => {
                    format!(
                        "{}{:<12} {:>10.2}",
                        prefix,
                        opt.label(),
                        opt.value().unwrap_or(Decimal::ZERO)
                    )
                }
            };

            let style = if is_selected {
                Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };

            let y = inner.y + i as u16;
            if y < inner.y + inner.height {
                frame.render_widget(
                    Paragraph::new(line).style(style),
                    Rect {
                        x: inner.x,
                        y,
                        width: inner.width,
                        height: 1,
                    },
                );

                if is_selected && matches!(opt, BudgetOption::Manual) {
                    let cursor_x = inner.x + 2 + 12 + 1 + display_width(&self.manual_input) as u16;
                    frame.set_cursor_position((cursor_x, y));
                }
            }
        }
    }

    fn help_text(&self) -> &'static str {
        " Enter: apply | Type: manual | Esc: cancel"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{key, test_state};
    use rust_decimal_macros::dec;

    #[test]
    fn test_new_with_average() {
        let modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        assert_eq!(modal.category, "Food");
        // Avg12Mo, Manual, Clear
        assert_eq!(modal.options.len(), 3);
        assert_eq!(modal.selected, 0);
        assert!(matches!(modal.options[2], BudgetOption::Clear));
        assert_eq!(modal.current_budget, Decimal::ZERO);
    }

    #[test]
    fn test_new_with_last_month() {
        let modal = BudgetEditorModal::new("Food".into(), None, Some(dec!(200)), dec!(100), None);
        // LastMonth, Avg12Mo, Manual, Clear
        assert_eq!(modal.options.len(), 4);
    }

    #[test]
    fn test_new_with_needed() {
        let modal = BudgetEditorModal::new(
            "Food".into(),
            Some(dec!(50)),
            Some(dec!(200)),
            dec!(100),
            None,
        );
        // Needed, LastMonth, Avg12Mo, Manual, Clear
        assert_eq!(modal.options.len(), 5);
        assert!(matches!(modal.options[0], BudgetOption::Needed(_)));
        assert!(matches!(modal.options[4], BudgetOption::Clear));
    }

    #[test]
    fn test_new_with_zero_needed_included() {
        let modal = BudgetEditorModal::new(
            "Food".into(),
            Some(dec!(0)),
            Some(dec!(200)),
            dec!(100),
            None,
        );
        // Needed, LastMonth, Avg12Mo, Manual, Clear
        assert_eq!(modal.options.len(), 5);
        assert!(matches!(modal.options[0], BudgetOption::Needed(_)));
        if let BudgetOption::Needed(v) = modal.options[0] {
            assert_eq!(v, dec!(0));
        }
    }

    #[test]
    fn test_new_stores_current_budget() {
        let modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), Some(dec!(500)));
        assert_eq!(modal.current_budget, dec!(500));
    }

    #[test]
    fn test_enter_applies_clear_option() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        modal.selected = 2;
        assert!(matches!(modal.options[2], BudgetOption::Clear));

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::ClearBudget(cat)) => {
                assert_eq!(cat, "Food");
            }
            _ => panic!("Expected ClearBudget action"),
        }
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_navigation_down() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        assert_eq!(modal.selected, 0);

        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.selected, 1);

        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert_eq!(modal.selected, 2);
    }

    #[test]
    fn test_navigation_up() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        modal.selected = 2;

        modal.handle_key(key(KeyCode::Up), &test_state());
        assert_eq!(modal.selected, 1);

        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert_eq!(modal.selected, 0);
    }

    #[test]
    fn test_navigation_boundaries() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);

        modal.handle_key(key(KeyCode::Up), &test_state());
        assert_eq!(modal.selected, 0);

        modal.selected = modal.options.len() - 1;
        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.selected, modal.options.len() - 1);
    }

    #[test]
    fn test_enter_applies_selected_average() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        modal.selected = 0;

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetBudget(cat, amount)) => {
                assert_eq!(cat, "Food");
                assert_eq!(amount, dec!(100));
            }
            _ => panic!("Expected SetBudget action"),
        }
    }

    #[test]
    fn test_typing_switches_to_manual() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        assert_eq!(modal.selected, 0);

        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        assert_eq!(modal.selected, modal.options.len() - 2);
        assert_eq!(modal.manual_input, "5");
    }

    #[test]
    fn test_manual_input_accumulates() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        modal.handle_key(key(KeyCode::Char('1')), &test_state());
        modal.handle_key(key(KeyCode::Char('2')), &test_state());
        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        modal.handle_key(key(KeyCode::Char('.')), &test_state());
        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());

        assert_eq!(modal.manual_input, "125.50");
    }

    #[test]
    fn test_backspace_on_manual() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        modal.selected = modal.options.len() - 2;
        modal.manual_input = "123".into();

        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.manual_input, "12");
    }

    #[test]
    fn test_enter_with_manual_input() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        modal.selected = modal.options.len() - 2;
        modal.manual_input = "200.50".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetBudget(_, amount)) => {
                assert_eq!(amount, dec!(200.50));
            }
            _ => panic!("Expected SetBudget action"),
        }
    }

    #[test]
    fn test_enter_with_empty_manual_continues() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        modal.selected = modal.options.len() - 2;

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Continue));
    }

    #[test]
    fn test_selected_value_returns_clear() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        modal.selected = 2;
        assert_eq!(modal.selected_value(), Some(Decimal::ZERO));
    }

    #[test]
    fn test_is_manual_selected() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        assert!(!modal.is_manual_selected());

        modal.selected = modal.options.len() - 2;
        assert!(modal.is_manual_selected());
    }

    #[test]
    fn test_minus_subtracts_from_current_budget() {
        let mut modal =
            BudgetEditorModal::new("Food".into(), None, None, dec!(100), Some(dec!(500)));
        modal.handle_key(key(KeyCode::Char('-')), &test_state());
        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());

        assert_eq!(modal.manual_input, "-50");

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetBudget(_, amount)) => {
                assert_eq!(amount, dec!(450));
            }
            _ => panic!("Expected SetBudget action"),
        }
    }

    #[test]
    fn test_plus_adds_to_current_budget() {
        let mut modal =
            BudgetEditorModal::new("Food".into(), None, None, dec!(100), Some(dec!(500)));
        modal.handle_key(key(KeyCode::Char('+')), &test_state());
        modal.handle_key(key(KeyCode::Char('1')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());

        assert_eq!(modal.manual_input, "+100");

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetBudget(_, amount)) => {
                assert_eq!(amount, dec!(600));
            }
            _ => panic!("Expected SetBudget action"),
        }
    }

    #[test]
    fn test_minus_with_zero_current_budget() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        modal.handle_key(key(KeyCode::Char('-')), &test_state());
        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetBudget(_, amount)) => {
                assert_eq!(amount, dec!(-50));
            }
            _ => panic!("Expected SetBudget action"),
        }
    }

    #[test]
    fn test_plus_with_decimal() {
        let mut modal =
            BudgetEditorModal::new("Food".into(), None, None, dec!(100), Some(dec!(200)));
        modal.handle_key(key(KeyCode::Char('+')), &test_state());
        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        modal.handle_key(key(KeyCode::Char('.')), &test_state());
        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());

        assert_eq!(modal.manual_input, "+50.50");

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetBudget(_, amount)) => {
                assert_eq!(amount, dec!(250.50));
            }
            _ => panic!("Expected SetBudget action"),
        }
    }

    #[test]
    fn test_plain_number_overwrites() {
        let mut modal =
            BudgetEditorModal::new("Food".into(), None, None, dec!(100), Some(dec!(500)));
        modal.handle_key(key(KeyCode::Char('3')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetBudget(_, amount)) => {
                assert_eq!(amount, dec!(300));
            }
            _ => panic!("Expected SetBudget action"),
        }
    }

    #[test]
    fn test_invalid_manual_input_continues() {
        let mut modal = BudgetEditorModal::new("Food".into(), None, None, dec!(100), None);
        modal.selected = modal.options.len() - 2;
        modal.manual_input = "5-0".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Continue));
    }
}
