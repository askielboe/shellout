use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::Line,
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::action::Action;
use crate::input::TextInput;
use crate::models::Transaction;
use crate::picker::fuzzy_score;
use crate::state::AppState;
use crate::utils::truncate;

use super::{Modal, ModalResult};

pub struct TransactionSearchModal {
    input: TextInput,
    transactions: Vec<(usize, Transaction)>,
    filtered: Vec<usize>,
    list_state: ListState,
}

impl TransactionSearchModal {
    pub fn new(transactions: Vec<(usize, Transaction)>) -> Self {
        let filtered: Vec<usize> = (0..transactions.len()).collect();
        let mut list_state = ListState::default();
        if !filtered.is_empty() {
            list_state.select(Some(0));
        }
        Self {
            input: TextInput::default(),
            transactions,
            filtered,
            list_state,
        }
    }

    fn update_filter(&mut self) {
        let query = &self.input.text;
        if query.is_empty() {
            self.filtered = (0..self.transactions.len()).collect();
            if self.filtered.is_empty() {
                self.list_state.select(None);
            } else {
                self.list_state.select(Some(0));
            }
            return;
        }
        let mut scored: Vec<_> = self
            .transactions
            .iter()
            .enumerate()
            .filter_map(|(i, (_, t))| {
                let desc_score = fuzzy_score(query, &t.description);
                let cat_score = fuzzy_score(query, t.display_category());
                let best_score = desc_score.max(cat_score);
                best_score.map(|s| (i, s))
            })
            .collect();

        scored.sort_by(|a, b| b.1.cmp(&a.1));
        self.filtered = scored.into_iter().map(|(i, _)| i).collect();

        if self.filtered.is_empty() {
            self.list_state.select(None);
        } else {
            self.list_state.select(Some(0));
        }
    }

    fn next(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1) % self.filtered.len(),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn previous(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => {
                if i == 0 {
                    self.filtered.len() - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn selected_filtered_index(&self) -> Option<usize> {
        self.list_state.selected().and_then(|i| {
            self.filtered.get(i).and_then(|&idx| {
                self.transactions.get(idx).map(|(original_idx, _)| *original_idx)
            })
        })
    }
}

impl Modal for TransactionSearchModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Enter => {
                if let Some(idx) = self.selected_filtered_index() {
                    ModalResult::Action(Action::JumpToTransaction(idx))
                } else {
                    ModalResult::Close
                }
            }
            KeyCode::Down | KeyCode::Tab => {
                self.next();
                ModalResult::Continue
            }
            KeyCode::Up | KeyCode::BackTab => {
                self.previous();
                ModalResult::Continue
            }
            _ => {
                self.input.handle_key(key.code);
                self.update_filter();
                ModalResult::Continue
            }
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let popup_width = 70.min(area.width.saturating_sub(4));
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
            .title(" Search Transactions ")
            .title_style(Style::new().bold().fg(Color::Cyan));

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let layout =
            Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).split(inner);

        let input_block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Yellow))
            .title(" Search ");

        let input_text = Paragraph::new(self.input.text.as_str()).block(input_block);
        frame.render_widget(input_text, layout[0]);

        let cursor_x = layout[0].x + 1 + self.input.cursor_display_offset() as u16;
        let cursor_y = layout[0].y + 1;
        frame.set_cursor_position((cursor_x, cursor_y));

        let max_items = layout[1].height.saturating_sub(0) as usize;
        let items: Vec<ListItem> = self
            .filtered
            .iter()
            .take(max_items)
            .filter_map(|&i| self.transactions.get(i))
            .map(|(_, t)| {
                let date = &t.date[..10.min(t.date.len())];
                let cat = t.display_category();
                let text = format!(
                    "{} {:>10.2} {}  {}",
                    date,
                    t.amount,
                    truncate(&t.description, 30),
                    truncate(cat, 20)
                );
                ListItem::new(Line::from(text))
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
        " Type to search | ↑/↓: select | Enter: jump | Esc: cancel"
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
    fn test_new_empty() {
        let modal = TransactionSearchModal::new(vec![]);
        assert!(modal.filtered.is_empty());
        assert!(modal.list_state.selected().is_none());
    }

    #[test]
    fn test_new_with_transactions() {
        let txns = vec![
            (0, make_transaction("1", "Groceries", Some("Food"))),
            (1, make_transaction("2", "Gas Station", Some("Transport"))),
        ];
        let modal = TransactionSearchModal::new(txns);
        assert_eq!(modal.filtered.len(), 2);
        assert_eq!(modal.list_state.selected(), Some(0));
    }

    #[test]
    fn test_filter_by_description() {
        let txns = vec![
            (0, make_transaction("1", "Groceries", Some("Food"))),
            (1, make_transaction("2", "Gas Station", Some("Transport"))),
            (2, make_transaction("3", "Grocery Store", Some("Food"))),
        ];
        let mut modal = TransactionSearchModal::new(txns);
        modal.input.text = "groc".to_string();
        modal.update_filter();
        assert_eq!(modal.filtered.len(), 2);
        assert!(modal.filtered.contains(&0));
        assert!(modal.filtered.contains(&2));
    }

    #[test]
    fn test_filter_by_category() {
        let txns = vec![
            (0, make_transaction("1", "Groceries", Some("Food"))),
            (1, make_transaction("2", "Gas Station", Some("Transport"))),
        ];
        let mut modal = TransactionSearchModal::new(txns);
        modal.input.text = "trans".to_string();
        modal.update_filter();
        assert_eq!(modal.filtered.len(), 1);
        assert_eq!(modal.filtered[0], 1);
    }

    #[test]
    fn test_navigation() {
        let txns = vec![
            (0, make_transaction("1", "A", None)),
            (1, make_transaction("2", "B", None)),
            (2, make_transaction("3", "C", None)),
        ];
        let mut modal = TransactionSearchModal::new(txns);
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
    fn test_selected_returns_original_index() {
        let txns = vec![
            (5, make_transaction("1", "A", None)),
            (10, make_transaction("2", "B", None)),
        ];
        let mut modal = TransactionSearchModal::new(txns);
        assert_eq!(modal.selected_filtered_index(), Some(5));
        modal.next();
        assert_eq!(modal.selected_filtered_index(), Some(10));
    }

    #[test]
    fn test_enter_returns_jump_action() {
        let txns = vec![(7, make_transaction("1", "Test", None))];
        let mut modal = TransactionSearchModal::new(txns);
        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Enter),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Action(Action::JumpToTransaction(7))));
    }

    #[test]
    fn test_esc_closes() {
        let mut modal = TransactionSearchModal::new(vec![]);
        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Esc),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Close));
    }
}
