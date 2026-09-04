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

use super::{ModalResult, render_popup_frame};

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

impl BudgetEditorModal {
    pub(crate) fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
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

    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState) {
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

    pub(crate) fn help_text(&self) -> &'static str {
        " Enter: apply | Type: manual | Esc: cancel"
    }
}

#[cfg(test)]
mod tests;
