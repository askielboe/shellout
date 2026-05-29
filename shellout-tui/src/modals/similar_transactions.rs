use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, Paragraph},
};

use crate::action::Action;
use crate::models::Transaction;
use crate::navigation::ListNavigator;
use crate::picker::payee_similarity;
use crate::state::AppState;
use crate::utils::{TransactionDisplayConfig, transaction_to_spans, truncate};

use super::{Modal, ModalResult, render_popup_frame};

const SIMILARITY_THRESHOLD: u32 = 100;

pub struct SimilarTransactionsModal {
    reference_payee: String,
    transactions: Vec<(usize, Transaction, u32)>,
    nav: ListNavigator,
}

impl SimilarTransactionsModal {
    pub fn new(reference_transaction: &Transaction, all_transactions: &[Transaction]) -> Self {
        let reference_payee = reference_transaction.description.clone();
        let reference_id = &reference_transaction.id;

        let mut scored: Vec<_> = all_transactions
            .iter()
            .enumerate()
            .filter_map(|(idx, t)| {
                if &t.id == reference_id {
                    return None;
                }
                let score = payee_similarity(&reference_payee, &t.description);
                if score >= SIMILARITY_THRESHOLD {
                    Some((idx, t.clone(), score))
                } else {
                    None
                }
            })
            .collect();

        scored.sort_by(|a, b| b.2.cmp(&a.2));

        Self {
            reference_payee,
            nav: ListNavigator::new(scored.len()),
            transactions: scored,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.transactions.is_empty()
    }

    fn selected_index(&self) -> Option<usize> {
        self.nav
            .selected()
            .and_then(|i| self.transactions.get(i))
            .map(|(idx, _, _)| *idx)
    }

    fn selected_transaction(&self) -> Option<&Transaction> {
        self.nav
            .selected()
            .and_then(|i| self.transactions.get(i))
            .map(|(_, t, _)| t)
    }

    pub fn update_transaction(&mut self, idx: usize, transaction: Transaction) {
        if let Some(entry) = self.transactions.iter_mut().find(|(i, _, _)| *i == idx) {
            entry.1 = transaction;
        }
    }
}

impl Modal for SimilarTransactionsModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Char('j') | KeyCode::Down => {
                self.nav.next();
                ModalResult::Continue
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.nav.previous();
                ModalResult::Continue
            }
            KeyCode::Enter => {
                if let Some(t) = self.selected_transaction() {
                    ModalResult::Action(Action::NavigateToTransaction(t.id.clone()))
                } else {
                    ModalResult::Close
                }
            }
            KeyCode::Char('c') => {
                if let Some(idx) = self.selected_index() {
                    ModalResult::Action(Action::OpenCategoryPickerForTransaction(idx))
                } else {
                    ModalResult::Continue
                }
            }
            KeyCode::Char(' ') => {
                if let Some(idx) = self.selected_index() {
                    ModalResult::Action(Action::ToggleClearedForTransaction(idx))
                } else {
                    ModalResult::Continue
                }
            }
            KeyCode::Char('m') => {
                if let Some(idx) = self.selected_index() {
                    ModalResult::Action(Action::ToggleNextMonthForTransaction(idx))
                } else {
                    ModalResult::Continue
                }
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let title = format!(" Similar to: {} ", truncate(&self.reference_payee, 40));
        let inner = render_popup_frame(frame, area, 80, 25, &title, Color::Cyan);

        let layout = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).split(inner);

        let count_text = format!(
            " {} similar transaction{}",
            self.transactions.len(),
            if self.transactions.len() == 1 {
                ""
            } else {
                "s"
            }
        );
        let count_para = Paragraph::new(count_text).style(Style::new().fg(Color::DarkGray));
        frame.render_widget(count_para, layout[0]);

        let config = TransactionDisplayConfig::default();

        let items: Vec<ListItem> = self
            .transactions
            .iter()
            .map(|(_, t, score)| {
                let mut spans = transaction_to_spans(t, &config);
                let score_display = format!("{:>3}%", score / 10);
                spans.push(Span::styled(
                    score_display,
                    Style::new().fg(Color::DarkGray),
                ));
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

        frame.render_stateful_widget(list, layout[1], &mut self.nav.list_state.clone());
    }

    fn handle_mouse_scroll(&mut self, delta: i16) {
        self.nav.scroll_viewport(delta);
    }

    fn help_text(&self) -> &'static str {
        " j/k: navigate | c: category | Space: clear | m: next month | Enter: go to | Esc: close"
    }
}

#[cfg(test)]
mod tests;
