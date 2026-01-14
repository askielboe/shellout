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
use crate::utils::{display_width, truncate};

use super::{Modal, ModalResult};

pub enum AllowanceOption {
    ToAssign(Decimal),
    LastMonth(Decimal),
    Avg3Mo(Decimal),
    Avg6Mo(Decimal),
    Avg12Mo(Decimal),
    Manual,
}

impl AllowanceOption {
    fn label(&self) -> &'static str {
        match self {
            AllowanceOption::ToAssign(_) => "To assign",
            AllowanceOption::LastMonth(_) => "Last month",
            AllowanceOption::Avg3Mo(_) => "Avg (3mo)",
            AllowanceOption::Avg6Mo(_) => "Avg (6mo)",
            AllowanceOption::Avg12Mo(_) => "Avg (12mo)",
            AllowanceOption::Manual => "Manual",
        }
    }

    fn value(&self) -> Option<Decimal> {
        match self {
            AllowanceOption::ToAssign(v) => Some(*v),
            AllowanceOption::LastMonth(v) => Some(*v),
            AllowanceOption::Avg3Mo(v) => Some(*v),
            AllowanceOption::Avg6Mo(v) => Some(*v),
            AllowanceOption::Avg12Mo(v) => Some(*v),
            AllowanceOption::Manual => None,
        }
    }
}

pub struct AllowanceEditorModal {
    pub category: String,
    pub options: Vec<AllowanceOption>,
    pub selected: usize,
    pub manual_input: String,
}

impl AllowanceEditorModal {
    pub fn new(
        category: String,
        to_assign: Option<Decimal>,
        last_month: Option<Decimal>,
        avg_3: Decimal,
        avg_6: Decimal,
        avg_12: Decimal,
    ) -> Self {
        let mut options = Vec::new();
        if let Some(ta) = to_assign {
            if ta > Decimal::ZERO {
                options.push(AllowanceOption::ToAssign(ta));
            }
        }
        if let Some(lm) = last_month {
            options.push(AllowanceOption::LastMonth(lm));
        }
        options.push(AllowanceOption::Avg3Mo(avg_3));
        options.push(AllowanceOption::Avg6Mo(avg_6));
        options.push(AllowanceOption::Avg12Mo(avg_12));
        options.push(AllowanceOption::Manual);
        Self {
            category,
            options,
            selected: 0,
            manual_input: String::new(),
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
            AllowanceOption::Manual => self.manual_input.parse().ok(),
            opt => opt.value(),
        }
    }

    fn is_manual_selected(&self) -> bool {
        matches!(self.options[self.selected], AllowanceOption::Manual)
    }
}

impl Modal for AllowanceEditorModal {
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
                if let Some(amount) = self.selected_value() {
                    ModalResult::Action(Action::SetAllowance(self.category.clone(), amount))
                } else {
                    ModalResult::Continue
                }
            }
            KeyCode::Backspace if self.is_manual_selected() => {
                self.manual_input.pop();
                ModalResult::Continue
            }
            KeyCode::Char(c) if c.is_ascii_digit() || c == '.' || c == '-' => {
                self.selected = self.options.len() - 1;
                self.manual_input.push(c);
                ModalResult::Continue
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let popup_width = 36.min(area.width.saturating_sub(4));
        let popup_height = (self.options.len() as u16 + 3).min(area.height.saturating_sub(4));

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
            .title(format!(" {} ", truncate(display_name, 24)))
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        for (i, opt) in self.options.iter().enumerate() {
            let is_selected = i == self.selected;
            let prefix = if is_selected { "▶ " } else { "  " };

            let line = match opt {
                AllowanceOption::Manual => {
                    let input_display = if self.manual_input.is_empty() {
                        "".to_string()
                    } else {
                        self.manual_input.clone()
                    };
                    format!("{}{:<12} {}", prefix, opt.label(), input_display)
                }
                _ => {
                    format!("{}{:<12} {:>10.2}", prefix, opt.label(), opt.value().unwrap_or(Decimal::ZERO))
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
                    Rect { x: inner.x, y, width: inner.width, height: 1 },
                );

                if is_selected && matches!(opt, AllowanceOption::Manual) {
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
    fn test_new_with_averages() {
        let modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        assert_eq!(modal.category, "Food");
        assert_eq!(modal.options.len(), 4);
        assert_eq!(modal.selected, 0);
    }

    #[test]
    fn test_new_with_last_month() {
        let modal = AllowanceEditorModal::new("Food".into(), None, Some(dec!(200)), dec!(150), dec!(120), dec!(100));
        assert_eq!(modal.options.len(), 5);
    }

    #[test]
    fn test_new_with_to_assign() {
        let modal = AllowanceEditorModal::new("Food".into(), Some(dec!(50)), Some(dec!(200)), dec!(150), dec!(120), dec!(100));
        assert_eq!(modal.options.len(), 6);
        assert!(matches!(modal.options[0], AllowanceOption::ToAssign(_)));
    }

    #[test]
    fn test_new_with_zero_to_assign_excluded() {
        let modal = AllowanceEditorModal::new("Food".into(), Some(dec!(0)), Some(dec!(200)), dec!(150), dec!(120), dec!(100));
        assert_eq!(modal.options.len(), 5);
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_navigation_down() {
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        assert_eq!(modal.selected, 0);

        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.selected, 1);

        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert_eq!(modal.selected, 2);
    }

    #[test]
    fn test_navigation_up() {
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        modal.selected = 2;

        modal.handle_key(key(KeyCode::Up), &test_state());
        assert_eq!(modal.selected, 1);

        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert_eq!(modal.selected, 0);
    }

    #[test]
    fn test_navigation_boundaries() {
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));

        modal.handle_key(key(KeyCode::Up), &test_state());
        assert_eq!(modal.selected, 0);

        modal.selected = modal.options.len() - 1;
        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.selected, modal.options.len() - 1);
    }

    #[test]
    fn test_enter_applies_selected_average() {
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        modal.selected = 1;

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetAllowance(cat, amount)) => {
                assert_eq!(cat, "Food");
                assert_eq!(amount, dec!(120));
            }
            _ => panic!("Expected SetAllowance action"),
        }
    }

    #[test]
    fn test_typing_switches_to_manual() {
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        assert_eq!(modal.selected, 0);

        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        assert_eq!(modal.selected, modal.options.len() - 1);
        assert_eq!(modal.manual_input, "5");
    }

    #[test]
    fn test_manual_input_accumulates() {
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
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
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        modal.selected = modal.options.len() - 1;
        modal.manual_input = "123".into();

        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.manual_input, "12");
    }

    #[test]
    fn test_enter_with_manual_input() {
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        modal.selected = modal.options.len() - 1;
        modal.manual_input = "200.50".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        match result {
            ModalResult::Action(Action::SetAllowance(_, amount)) => {
                assert_eq!(amount, dec!(200.50));
            }
            _ => panic!("Expected SetAllowance action"),
        }
    }

    #[test]
    fn test_enter_with_empty_manual_continues() {
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        modal.selected = modal.options.len() - 1;

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Continue));
    }

    #[test]
    fn test_selected_value_returns_average() {
        let modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        assert_eq!(modal.selected_value(), Some(dec!(150)));
    }

    #[test]
    fn test_is_manual_selected() {
        let mut modal = AllowanceEditorModal::new("Food".into(), None, None, dec!(150), dec!(120), dec!(100));
        assert!(!modal.is_manual_selected());

        modal.selected = modal.options.len() - 1;
        assert!(modal.is_manual_selected());
    }
}
