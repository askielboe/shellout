use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    widgets::Paragraph,
};

use crate::action::Action;
use crate::app::create_temp_state;
use crate::components::Component;
use crate::components::transactions::{ColumnVisibility, TransactionsView};
use crate::models::Transaction;
use crate::navigation::handle_list_navigation_key;
use crate::state::AppState;

use super::{Modal, ModalResult, render_popup_frame};

pub struct TransactionMatcherModal {
    pub schedule_id: String,
    pub candidates: Vec<Transaction>,
    pub view: TransactionsView,
    pending_nav_key: Option<char>,
}

impl TransactionMatcherModal {
    pub fn new(schedule_id: String, candidates: Vec<Transaction>) -> Self {
        let columns = ColumnVisibility {
            status: false,
            next_month: false,
            notes: false,
            date: true,
            payee: true,
            category: false,
            amount: true,
            balance: false,
            account: true,
        };
        let mut view = TransactionsView::new(candidates.len()).with_columns(columns);
        if !candidates.is_empty() {
            view.select(0);
        }
        Self {
            schedule_id,
            candidates,
            view,
            pending_nav_key: None,
        }
    }
}

impl Modal for TransactionMatcherModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        let nav_result = handle_list_navigation_key(&mut self.view, key, self.pending_nav_key);
        self.pending_nav_key = nav_result.pending;
        if nav_result.action.is_some() {
            return ModalResult::Continue;
        }

        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Enter => {
                if let Some(selected) = self.view.selected_index()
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

        let indices: Vec<usize> = (0..self.candidates.len()).collect();
        let state = create_temp_state(&self.candidates, &indices);
        self.view.update_count(self.candidates.len());
        self.view.render(frame, inner, &state, true);
    }

    fn handle_mouse_scroll(&mut self, delta: i16) {
        self.view.handle_mouse_scroll(delta);
    }

    fn help_text(&self) -> &'static str {
        " Enter: match | Esc: cancel"
    }
}

#[cfg(test)]
mod tests;
