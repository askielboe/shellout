use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style, Stylize},
    text::Line,
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};
use rust_decimal::Decimal;

use crate::action::Action;
use crate::models::Transaction;
use crate::state::AppState;
use crate::utils::truncate;

use super::{Modal, ModalResult};

pub struct TransactionMatcherModal {
    pub schedule_id: String,
    pub candidates: Vec<Transaction>,
    pub list_state: ListState,
}

impl TransactionMatcherModal {
    pub fn new(schedule_id: String, candidates: Vec<Transaction>) -> Self {
        let mut list_state = ListState::default();
        if !candidates.is_empty() {
            list_state.select(Some(0));
        }
        Self {
            schedule_id,
            candidates,
            list_state,
        }
    }
}

impl Modal for TransactionMatcherModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Down | KeyCode::Char('j') => {
                let current = self.list_state.selected().unwrap_or(0);
                let next = (current + 1).min(self.candidates.len().saturating_sub(1));
                self.list_state.select(Some(next));
                ModalResult::Continue
            }
            KeyCode::Up | KeyCode::Char('k') => {
                let current = self.list_state.selected().unwrap_or(0);
                self.list_state.select(Some(current.saturating_sub(1)));
                ModalResult::Continue
            }
            KeyCode::Enter => {
                if let Some(selected) = self.list_state.selected() {
                    if let Some(transaction) = self.candidates.get(selected) {
                        return ModalResult::Action(Action::MatchTransaction(
                            self.schedule_id.clone(),
                            transaction.id.clone(),
                        ));
                    }
                }
                ModalResult::Continue
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let popup_width = 80.min(area.width.saturating_sub(4));
        let popup_height = 20.min(area.height.saturating_sub(4));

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
            .title(" Match Transaction ")
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        if self.candidates.is_empty() {
            let text = Paragraph::new("No matching transactions found.\nPress Esc to cancel.")
                .style(Style::new().fg(Color::DarkGray));
            frame.render_widget(text, inner);
            return;
        }

        let items: Vec<ListItem> = self.candidates.iter()
            .map(|t| {
                let date = t.date.get(0..10).unwrap_or(&t.date);
                let amount_style = if t.amount < Decimal::ZERO {
                    Style::new().fg(Color::Red)
                } else {
                    Style::new().fg(Color::Green)
                };
                let line = Line::from(vec![
                    ratatui::text::Span::raw(format!("{} ", date)),
                    ratatui::text::Span::styled(format!("{:>10.2} ", t.amount), amount_style),
                    ratatui::text::Span::raw(truncate(&t.description, 35)),
                    ratatui::text::Span::raw(" "),
                    ratatui::text::Span::styled(truncate(&t.account_name, 15), Style::new().fg(Color::DarkGray)),
                ]);
                ListItem::new(line)
            })
            .collect();

        let list = List::new(items)
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, inner, &mut self.list_state.clone());
    }

    fn help_text(&self) -> &'static str {
        " ↑/↓: select | Enter: match | Esc: cancel"
    }
}
