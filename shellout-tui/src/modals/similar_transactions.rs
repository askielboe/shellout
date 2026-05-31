use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{Frame, layout::Rect, style::Color};

use crate::action::Action;
use crate::app::create_temp_state;
use crate::components::Component;
use crate::components::transactions::TransactionsView;
use crate::models::Transaction;
use crate::navigation::handle_list_navigation_key;
use crate::picker::payee_similarity;
use crate::state::AppState;
use crate::utils::truncate;

use super::{Modal, ModalResult, render_popup_frame};

const SIMILARITY_THRESHOLD: u32 = 100;

pub struct SimilarTransactionsModal {
    reference_payee: String,
    /// Snapshot of the matched transactions, in similarity order. Refreshed
    /// from `App::all_transactions` after any external mutation.
    transactions: Vec<Transaction>,
    /// `transactions[i]` corresponds to `App::all_transactions[global_indices[i]]`.
    global_indices: Vec<usize>,
    view: TransactionsView,
    pending_nav_key: Option<char>,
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

        scored.sort_by_key(|s| std::cmp::Reverse(s.2));

        let global_indices: Vec<usize> = scored.iter().map(|(i, _, _)| *i).collect();
        let transactions: Vec<Transaction> = scored.into_iter().map(|(_, t, _)| t).collect();

        let mut view = TransactionsView::new(transactions.len());
        view.set_title(format!("Similar to: {}", truncate(&reference_payee, 40)));
        if !transactions.is_empty() {
            view.select(0);
        }

        Self {
            reference_payee,
            transactions,
            global_indices,
            view,
            pending_nav_key: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.transactions.is_empty()
    }

    /// Indices into `App::all_transactions` for the rows currently selected
    /// (single row in normal mode, the visual range in visual mode).
    pub fn selected_global_indices(&self) -> Vec<usize> {
        let Some((start, end)) = self.view.selected_range() else {
            return vec![];
        };
        (start..=end)
            .filter_map(|i| self.global_indices.get(i).copied())
            .collect()
    }

    /// Re-pull snapshot from the authoritative `all_transactions` so the
    /// rendered rows reflect mutations applied via `App` handlers.
    pub fn refresh_from(&mut self, all_transactions: &[Transaction]) {
        for (slot, &global_idx) in self.transactions.iter_mut().zip(self.global_indices.iter()) {
            if let Some(t) = all_transactions.get(global_idx) {
                *slot = t.clone();
            }
        }
    }

    fn is_visual_mode(&self) -> bool {
        self.view.is_visual_mode()
    }
}

impl Modal for SimilarTransactionsModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        let nav_result = handle_list_navigation_key(&mut self.view, key, self.pending_nav_key);
        self.pending_nav_key = nav_result.pending;
        if nav_result.action.is_some() {
            return ModalResult::Continue;
        }

        match key.code {
            KeyCode::Esc => {
                if self.is_visual_mode() {
                    self.view.exit_visual_mode();
                    ModalResult::Continue
                } else {
                    ModalResult::Close
                }
            }
            KeyCode::Char('v') => {
                if self.is_visual_mode() {
                    self.view.exit_visual_mode();
                } else {
                    self.view.enter_visual_mode();
                }
                ModalResult::Continue
            }
            KeyCode::Enter => {
                if let Some(local_idx) = self.view.selected_index()
                    && let Some(t) = self.transactions.get(local_idx)
                {
                    ModalResult::Action(Action::NavigateToTransaction(t.id.clone()))
                } else {
                    ModalResult::Close
                }
            }
            KeyCode::Char('c') => {
                if self.is_visual_mode() {
                    ModalResult::Action(Action::OpenCategoryPickerBulk)
                } else if let Some(global_idx) = self.cursor_global_index() {
                    ModalResult::Action(Action::OpenCategoryPickerForTransaction(global_idx))
                } else {
                    ModalResult::Continue
                }
            }
            KeyCode::Char(' ') => {
                if self.is_visual_mode() {
                    ModalResult::Action(Action::ToggleClearedBulk)
                } else if let Some(global_idx) = self.cursor_global_index() {
                    ModalResult::Action(Action::ToggleClearedForTransaction(global_idx))
                } else {
                    ModalResult::Continue
                }
            }
            KeyCode::Char('m') => {
                if self.is_visual_mode() {
                    ModalResult::Action(Action::ToggleNextMonthBulk)
                } else if let Some(global_idx) = self.cursor_global_index() {
                    ModalResult::Action(Action::ToggleNextMonthForTransaction(global_idx))
                } else {
                    ModalResult::Continue
                }
            }
            _ => ModalResult::Continue,
        }
    }

    fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let title = format!(" Similar to: {} ", truncate(&self.reference_payee, 40));
        let inner = render_popup_frame(frame, area, 140, 40, &title, Color::Cyan);

        let indices: Vec<usize> = (0..self.transactions.len()).collect();
        let state = create_temp_state(&self.transactions, &indices);
        self.view.update_count(self.transactions.len());
        self.view.render(frame, inner, &state, true);
    }

    fn handle_mouse_scroll(&mut self, delta: i16) {
        self.view.handle_mouse_scroll(delta);
    }

    fn help_text(&self) -> &'static str {
        " j/k: navigate | v: visual | c: category | Space: clear | m: next month | Enter: go to | Esc: close"
    }
}

impl SimilarTransactionsModal {
    fn cursor_global_index(&self) -> Option<usize> {
        self.view
            .selected_index()
            .and_then(|i| self.global_indices.get(i).copied())
    }
}

#[cfg(test)]
mod tests;
