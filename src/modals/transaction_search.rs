use crossterm::event::KeyEvent;
use ratatui::{Frame, layout::Rect, text::Line, widgets::ListItem};

use crate::action::Action;
use crate::models::Transaction;
use crate::picker::fuzzy_score;
use crate::state::AppState;
use crate::utils::truncate;

use super::{Modal, ModalResult, SearchItem, SearchModal};

pub struct TransactionSearchItem {
    original_index: usize,
    transaction: Transaction,
}

impl SearchItem for TransactionSearchItem {
    fn search_score(&self, query: &str) -> Option<u32> {
        let desc_score = fuzzy_score(query, &self.transaction.description);
        let cat_score = fuzzy_score(query, self.transaction.display_category());
        let amount_str = format!("{:.2}", self.transaction.amount);
        let amount_score = fuzzy_score(query, &amount_str);
        desc_score.max(cat_score).max(amount_score)
    }

    fn to_list_item(&self) -> ListItem<'static> {
        let t = &self.transaction;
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
    }

    fn original_index(&self) -> usize {
        self.original_index
    }
}

pub struct TransactionSearchModal(SearchModal<TransactionSearchItem>);

impl TransactionSearchModal {
    pub fn new(transactions: Vec<(usize, Transaction)>) -> Self {
        let items: Vec<TransactionSearchItem> = transactions
            .into_iter()
            .map(|(idx, t)| TransactionSearchItem {
                original_index: idx,
                transaction: t,
            })
            .collect();
        Self(SearchModal::new(
            items,
            " Search Transactions ",
            70,
            20,
            " Type to search | Enter: jump | Esc: cancel",
            Action::JumpToTransaction,
        ))
    }
}

impl Modal for TransactionSearchModal {
    fn handle_key(&mut self, key: KeyEvent, state: &AppState) -> ModalResult {
        self.0.handle_key(key, state)
    }

    fn render(&self, frame: &mut Frame, area: Rect, state: &AppState) {
        self.0.render(frame, area, state)
    }

    fn help_text(&self) -> &'static str {
        self.0.help_text()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::TestTransaction;
    use crossterm::event::KeyCode;
    use rust_decimal::Decimal;

    fn tx(id: &str, desc: &str, category: Option<&str>) -> Transaction {
        let mut b = TestTransaction::new()
            .id(id)
            .description(desc)
            .amount(Decimal::new(-1000, 2));
        if let Some(cat) = category {
            b = b.category(cat);
        }
        b.build()
    }

    #[test]
    fn test_new_empty() {
        let modal = TransactionSearchModal::new(vec![]);
        assert!(modal.0.filtered().is_empty());
        assert!(modal.0.selected().is_none());
    }

    #[test]
    fn test_new_with_transactions() {
        let txns = vec![
            (0, tx("1", "Groceries", Some("Food"))),
            (1, tx("2", "Gas Station", Some("Transport"))),
        ];
        let modal = TransactionSearchModal::new(txns);
        assert_eq!(modal.0.filtered().len(), 2);
        assert_eq!(modal.0.selected(), Some(0));
    }

    #[test]
    fn test_filter_by_description() {
        let txns = vec![
            (0, tx("1", "Groceries", Some("Food"))),
            (1, tx("2", "Gas Station", Some("Transport"))),
            (2, tx("3", "Grocery Store", Some("Food"))),
        ];
        let mut modal = TransactionSearchModal::new(txns);
        modal.0.set_query("groc");
        assert_eq!(modal.0.filtered().len(), 2);
        assert!(modal.0.filtered().contains(&0));
        assert!(modal.0.filtered().contains(&2));
    }

    #[test]
    fn test_filter_by_category() {
        let txns = vec![
            (0, tx("1", "Groceries", Some("Food"))),
            (1, tx("2", "Gas Station", Some("Transport"))),
        ];
        let mut modal = TransactionSearchModal::new(txns);
        modal.0.set_query("trans");
        assert_eq!(modal.0.filtered().len(), 1);
        assert_eq!(modal.0.filtered()[0], 1);
    }

    #[test]
    fn test_navigation() {
        let txns = vec![
            (0, tx("1", "A", None)),
            (1, tx("2", "B", None)),
            (2, tx("3", "C", None)),
        ];
        let mut modal = TransactionSearchModal::new(txns);
        assert_eq!(modal.0.selected(), Some(0));
        modal.0.nav_next();
        assert_eq!(modal.0.selected(), Some(1));
        modal.0.nav_next();
        assert_eq!(modal.0.selected(), Some(2));
        modal.0.nav_next();
        assert_eq!(modal.0.selected(), Some(0));
        modal.0.nav_previous();
        assert_eq!(modal.0.selected(), Some(2));
    }

    #[test]
    fn test_selected_returns_original_index() {
        let txns = vec![(5, tx("1", "A", None)), (10, tx("2", "B", None))];
        let mut modal = TransactionSearchModal::new(txns);
        assert_eq!(modal.0.selected_original_index(), Some(5));
        modal.0.nav_next();
        assert_eq!(modal.0.selected_original_index(), Some(10));
    }

    #[test]
    fn test_enter_returns_jump_action() {
        let txns = vec![(7, tx("1", "Test", None))];
        let mut modal = TransactionSearchModal::new(txns);
        let result = modal.handle_key(KeyEvent::from(KeyCode::Enter), &crate::app::dummy_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::JumpToTransaction(7))
        ));
    }

    #[test]
    fn test_esc_closes() {
        let mut modal = TransactionSearchModal::new(vec![]);
        let result = modal.handle_key(KeyEvent::from(KeyCode::Esc), &crate::app::dummy_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_filter_by_amount() {
        let txns = vec![
            (
                0,
                TestTransaction::new()
                    .id("1")
                    .description("A")
                    .amount(Decimal::new(-1234, 2))
                    .build(),
            ),
            (
                1,
                TestTransaction::new()
                    .id("2")
                    .description("B")
                    .amount(Decimal::new(-5678, 2))
                    .build(),
            ),
            (
                2,
                TestTransaction::new()
                    .id("3")
                    .description("C")
                    .amount(Decimal::new(-1200, 2))
                    .build(),
            ),
        ];
        let mut modal = TransactionSearchModal::new(txns);
        modal.0.set_query("12.34");
        assert_eq!(modal.0.filtered().len(), 1);
        assert_eq!(modal.0.filtered()[0], 0);
    }
}
