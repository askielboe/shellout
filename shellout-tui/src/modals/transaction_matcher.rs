use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{List, ListItem, ListState, Paragraph},
};

use crate::action::Action;
use crate::models::Transaction;
use crate::state::AppState;
use crate::utils::{TransactionDisplayConfig, transaction_to_spans};

use super::{Modal, ModalResult, render_popup_frame};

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
                if let Some(selected) = self.list_state.selected()
                    && let Some(transaction) = self.candidates.get(selected)
                {
                    return ModalResult::Action(Action::MatchTransaction(
                        self.schedule_id.clone(),
                        transaction.id.clone(),
                    ));
                }
                ModalResult::Continue
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let inner = render_popup_frame(frame, area, 80, 20, " Match Transaction ", Color::Cyan);

        if self.candidates.is_empty() {
            let text = Paragraph::new("No matching transactions found.\nPress Esc to cancel.")
                .style(Style::new().fg(Color::DarkGray));
            frame.render_widget(text, inner);
            return;
        }

        let config = TransactionDisplayConfig {
            show_status: false,
            show_category: false,
            show_account: true,
            payee_width: 35,
            ..Default::default()
        };

        let items: Vec<ListItem> = self
            .candidates
            .iter()
            .map(|t| {
                let spans = transaction_to_spans(t, &config);
                ListItem::new(Line::from(spans))
            })
            .collect();

        let list = List::new(items)
            .highlight_style(
                Style::new()
                    .add_modifier(Modifier::REVERSED)
                    .fg(Color::Cyan),
            )
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, inner, &mut self.list_state.clone());
    }

    fn handle_mouse_scroll(&mut self, delta: i16) {
        crate::navigation::scroll_list_viewport(
            &mut self.list_state,
            delta,
            self.candidates.len(),
            12,
        );
    }

    fn help_text(&self) -> &'static str {
        " Enter: match | Esc: cancel"
    }
}

#[cfg(test)]
mod tests;
