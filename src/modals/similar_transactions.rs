use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::action::Action;
use crate::models::Transaction;
use crate::picker::payee_similarity;
use crate::state::AppState;
use crate::utils::truncate;

use super::{Modal, ModalResult};

const SIMILARITY_THRESHOLD: u32 = 100;

pub struct SimilarTransactionsModal {
    reference_payee: String,
    transactions: Vec<(usize, Transaction, u32)>,
    list_state: ListState,
}

impl SimilarTransactionsModal {
    pub fn new(
        reference_transaction: &Transaction,
        all_transactions: &[Transaction],
    ) -> Self {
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

        let mut list_state = ListState::default();
        if !scored.is_empty() {
            list_state.select(Some(0));
        }

        Self {
            reference_payee,
            transactions: scored,
            list_state,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.transactions.is_empty()
    }

    fn next(&mut self) {
        if self.transactions.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1) % self.transactions.len(),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn previous(&mut self) {
        if self.transactions.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => {
                if i == 0 {
                    self.transactions.len() - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn selected_index(&self) -> Option<usize> {
        self.list_state
            .selected()
            .and_then(|i| self.transactions.get(i))
            .map(|(idx, _, _)| *idx)
    }

    fn selected_transaction(&self) -> Option<&Transaction> {
        self.list_state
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
                self.next();
                ModalResult::Continue
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.previous();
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
        let popup_width = 80.min(area.width.saturating_sub(4));
        let popup_height = 25.min(area.height.saturating_sub(4));

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let title = format!(" Similar to: {} ", truncate(&self.reference_payee, 40));
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(title)
            .title_style(Style::new().bold().fg(Color::Cyan));

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let layout = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).split(inner);

        let count_text = format!(
            " {} similar transaction{}",
            self.transactions.len(),
            if self.transactions.len() == 1 { "" } else { "s" }
        );
        let count_para = Paragraph::new(count_text).style(Style::new().fg(Color::DarkGray));
        frame.render_widget(count_para, layout[0]);

        let items: Vec<ListItem> = self
            .transactions
            .iter()
            .map(|(_, t, score)| {
                let date = &t.date[..10.min(t.date.len())];
                let cat = t.display_category();

                let status = if t.reconciled {
                    "🔒"
                } else if t.cleared {
                    "✓ "
                } else if t.next_month {
                    "→ "
                } else {
                    "  "
                };

                let score_display = format!("{:>3}%", score / 10);

                let spans = vec![
                    Span::styled(status, Style::new().fg(Color::Green)),
                    Span::raw(format!("{} ", date)),
                    Span::styled(
                        format!("{:>10.2} ", t.amount),
                        if t.amount.is_sign_negative() {
                            Style::new().fg(Color::Red)
                        } else {
                            Style::new().fg(Color::Green)
                        },
                    ),
                    Span::raw(format!("{:<30} ", truncate(&t.description, 30))),
                    Span::styled(
                        format!("{:<15} ", truncate(cat, 15)),
                        Style::new().fg(Color::DarkGray),
                    ),
                    Span::styled(score_display, Style::new().fg(Color::DarkGray)),
                ];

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

        frame.render_stateful_widget(list, layout[1], &mut self.list_state.clone());
    }

    fn help_text(&self) -> &'static str {
        " j/k: navigate | c: category | Space: clear | m: next month | Enter: go to | Esc: close"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;

    fn make_transaction(id: &str, desc: &str, category: Option<&str>) -> Transaction {
        Transaction {
            id: id.to_string(),
            account_name: "Test".to_string(),
            date: "2024-01-15".to_string(),
            description: desc.to_string(),
            category_name: category.unwrap_or("").to_string(),
            user_category: None,
            amount: Decimal::new(-1000, 2),
            balance: Decimal::ZERO,
            currency: "DKK".to_string(),
            cleared: false,
            reconciled: false,
            next_month: false,
        }
    }

    #[test]
    fn test_new_excludes_reference() {
        let ref_tx = make_transaction("ref", "NETTO STORE", None);
        let all = vec![
            ref_tx.clone(),
            make_transaction("1", "NETTO STORE 123", None),
            make_transaction("2", "WALMART", None),
        ];
        let modal = SimilarTransactionsModal::new(&ref_tx, &all);
        assert_eq!(modal.transactions.len(), 1);
        assert_eq!(modal.transactions[0].1.id, "1");
    }

    #[test]
    fn test_navigation() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![
            ref_tx.clone(),
            make_transaction("1", "NETTO 1", None),
            make_transaction("2", "NETTO 2", None),
            make_transaction("3", "NETTO 3", None),
        ];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
        assert_eq!(modal.list_state.selected(), Some(0));
        modal.next();
        assert_eq!(modal.list_state.selected(), Some(1));
        modal.next();
        assert_eq!(modal.list_state.selected(), Some(2));
        modal.next();
        assert_eq!(modal.list_state.selected(), Some(0));
        modal.previous();
        assert_eq!(modal.list_state.selected(), Some(2));
    }

    #[test]
    fn test_selected_index() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![
            make_transaction("0", "UNRELATED", None),
            ref_tx.clone(),
            make_transaction("2", "NETTO STORE", None),
        ];
        let modal = SimilarTransactionsModal::new(&ref_tx, &all);
        assert_eq!(modal.selected_index(), Some(2));
    }

    #[test]
    fn test_empty_when_no_similar() {
        let ref_tx = make_transaction("ref", "UNIQUE PAYEE", None);
        let all = vec![
            ref_tx.clone(),
            make_transaction("1", "COMPLETELY DIFFERENT", None),
        ];
        let modal = SimilarTransactionsModal::new(&ref_tx, &all);
        assert!(modal.is_empty());
    }

    #[test]
    fn test_update_transaction() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![
            ref_tx.clone(),
            make_transaction("1", "NETTO 1", None),
            make_transaction("2", "NETTO 2", None),
        ];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

        let mut updated = make_transaction("1", "NETTO 1", Some("Food"));
        updated.cleared = true;

        modal.update_transaction(1, updated);

        let t = modal.selected_transaction().unwrap();
        assert_eq!(t.display_category(), "Food");
        assert!(t.cleared);
    }

    #[test]
    fn test_update_transaction_nonexistent_index() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![
            ref_tx.clone(),
            make_transaction("1", "NETTO 1", None),
        ];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

        let updated = make_transaction("99", "NETTO 99", Some("Food"));
        modal.update_transaction(99, updated);

        assert_eq!(modal.transactions.len(), 1);
    }

    #[test]
    fn test_handle_key_escape_closes() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![ref_tx.clone(), make_transaction("1", "NETTO 1", None)];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Esc),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_handle_key_j_navigates_down() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![
            ref_tx.clone(),
            make_transaction("1", "NETTO 1", None),
            make_transaction("2", "NETTO 2", None),
        ];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
        assert_eq!(modal.list_state.selected(), Some(0));

        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Char('j')),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Continue));
        assert_eq!(modal.list_state.selected(), Some(1));
    }

    #[test]
    fn test_handle_key_k_navigates_up() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![
            ref_tx.clone(),
            make_transaction("1", "NETTO 1", None),
            make_transaction("2", "NETTO 2", None),
        ];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
        modal.next();
        assert_eq!(modal.list_state.selected(), Some(1));

        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Char('k')),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Continue));
        assert_eq!(modal.list_state.selected(), Some(0));
    }

    #[test]
    fn test_handle_key_enter_navigates_to_transaction() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![ref_tx.clone(), make_transaction("1", "NETTO 1", None)];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Enter),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Action(Action::NavigateToTransaction(ref id)) if id == "1"));
    }

    #[test]
    fn test_handle_key_c_opens_category_picker() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![ref_tx.clone(), make_transaction("1", "NETTO 1", None)];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Char('c')),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Action(Action::OpenCategoryPickerForTransaction(1))));
    }

    #[test]
    fn test_handle_key_space_toggles_cleared() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![ref_tx.clone(), make_transaction("1", "NETTO 1", None)];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Char(' ')),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Action(Action::ToggleClearedForTransaction(1))));
    }

    #[test]
    fn test_handle_key_m_toggles_next_month() {
        let ref_tx = make_transaction("ref", "NETTO", None);
        let all = vec![ref_tx.clone(), make_transaction("1", "NETTO 1", None)];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Char('m')),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Action(Action::ToggleNextMonthForTransaction(1))));
    }

    #[test]
    fn test_handle_key_on_empty_modal() {
        let ref_tx = make_transaction("ref", "UNIQUE", None);
        let all = vec![ref_tx.clone(), make_transaction("1", "DIFFERENT", None)];
        let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
        assert!(modal.is_empty());

        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Char('c')),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Continue));

        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Enter),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Close));
    }
}
