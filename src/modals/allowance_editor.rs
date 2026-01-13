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
use crate::utils::truncate;

use super::{Modal, ModalResult};

pub enum AllowanceOption {
    Avg12Mo(Decimal),
    Avg6Mo(Decimal),
    Avg3Mo(Decimal),
    LastMonth(Decimal),
    Manual,
}

impl AllowanceOption {
    fn label(&self) -> &'static str {
        match self {
            AllowanceOption::Avg12Mo(_) => "Avg (12mo)",
            AllowanceOption::Avg6Mo(_) => "Avg (6mo)",
            AllowanceOption::Avg3Mo(_) => "Avg (3mo)",
            AllowanceOption::LastMonth(_) => "Last month",
            AllowanceOption::Manual => "Manual",
        }
    }

    fn value(&self) -> Option<Decimal> {
        match self {
            AllowanceOption::Avg12Mo(v) => Some(*v),
            AllowanceOption::Avg6Mo(v) => Some(*v),
            AllowanceOption::Avg3Mo(v) => Some(*v),
            AllowanceOption::LastMonth(v) => Some(*v),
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
    pub fn new(category: String, avg_12: Decimal, avg_6: Decimal, avg_3: Decimal, last_month: Option<Decimal>) -> Self {
        let mut options = vec![
            AllowanceOption::Avg12Mo(avg_12),
            AllowanceOption::Avg6Mo(avg_6),
            AllowanceOption::Avg3Mo(avg_3),
        ];
        if let Some(lm) = last_month {
            options.push(AllowanceOption::LastMonth(lm));
        }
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
                    let cursor_x = inner.x + 2 + 12 + 1 + self.manual_input.len() as u16;
                    frame.set_cursor_position((cursor_x, y));
                }
            }
        }
    }

    fn help_text(&self) -> &'static str {
        " j/k: select | Enter: apply | Type: manual | Esc: cancel"
    }
}
