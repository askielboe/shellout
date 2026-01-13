use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::Rect,
    style::{Color, Style, Stylize},
    text::Line,
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};
use rust_decimal::Decimal;

use crate::action::Action;
use crate::state::AppState;
use crate::utils::truncate;

use super::{Modal, ModalResult};

pub struct ReconciliationModal {
    pub account_name: String,
    pub input: String,
    pub cleared_balance: Decimal,
    pub reconciled_balance: Decimal,
}

impl ReconciliationModal {
    pub fn new(account_name: String, cleared_balance: Decimal, reconciled_balance: Decimal) -> Self {
        Self {
            account_name,
            input: String::new(),
            cleared_balance,
            reconciled_balance,
        }
    }
}

impl Modal for ReconciliationModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Enter => {
                if let Ok(statement_balance) = self.input.parse::<Decimal>() {
                    let expected = self.reconciled_balance + self.cleared_balance;
                    let diff = (statement_balance - expected).abs();
                    if diff < Decimal::new(1, 2) {
                        return ModalResult::Action(Action::FinishReconciliation);
                    }
                }
                ModalResult::Continue
            }
            KeyCode::Backspace => {
                self.input.pop();
                ModalResult::Continue
            }
            KeyCode::Char(c) if c.is_ascii_digit() || c == '.' || c == '-' => {
                self.input.push(c);
                ModalResult::Continue
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let popup_width = 50.min(area.width.saturating_sub(4));
        let popup_height = 12;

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
            .title(format!(" Reconcile: {} ", truncate(&self.account_name, 25)))
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let expected_balance = self.reconciled_balance + self.cleared_balance;
        let statement_balance: Decimal = self.input.parse().unwrap_or(Decimal::ZERO);
        let difference = statement_balance - expected_balance;

        let diff_style = if difference.abs() < Decimal::new(1, 2) {
            Style::new().fg(Color::Green)
        } else {
            Style::new().fg(Color::Red)
        };

        let lines = vec![
            Line::from(vec![
                ratatui::text::Span::raw(" Reconciled balance:  "),
                ratatui::text::Span::styled(format!("{:>12.2}", self.reconciled_balance), Style::new().fg(Color::DarkGray)),
            ]),
            Line::from(vec![
                ratatui::text::Span::raw(" + Cleared balance:   "),
                ratatui::text::Span::styled(format!("{:>12.2}", self.cleared_balance), Style::new().fg(Color::Green)),
            ]),
            Line::from(vec![
                ratatui::text::Span::raw(" = Expected balance:  "),
                ratatui::text::Span::styled(format!("{:>12.2}", expected_balance), Style::new().bold()),
            ]),
            Line::from(""),
            Line::from(vec![
                ratatui::text::Span::raw(" Statement balance:   "),
                ratatui::text::Span::styled(format!("{:>12}", if self.input.is_empty() { "_".to_string() } else { self.input.clone() }), Style::new().bold().fg(Color::Yellow)),
            ]),
            Line::from(""),
            Line::from(vec![
                ratatui::text::Span::raw(" Difference:          "),
                ratatui::text::Span::styled(format!("{:>12.2}", difference), diff_style),
            ]),
            Line::from(""),
            if difference.abs() < Decimal::new(1, 2) {
                Line::from(ratatui::text::Span::styled(" Press Enter to reconcile", Style::new().fg(Color::Green)))
            } else {
                Line::from(ratatui::text::Span::styled(" Balances must match to reconcile", Style::new().fg(Color::DarkGray)))
            },
        ];

        let text = Paragraph::new(lines);
        frame.render_widget(text, inner);
    }

    fn help_text(&self) -> &'static str {
        " Enter statement balance | Enter: reconcile | Esc: cancel"
    }
}
