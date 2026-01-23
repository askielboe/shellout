use crossterm::event::KeyEvent;
use ratatui::{Frame, layout::Rect, text::Line, widgets::ListItem};

use crate::action::Action;
use crate::components::budget::BudgetItem;
use crate::picker::fuzzy_score;
use crate::state::AppState;

use super::{Modal, ModalResult, SearchItem, SearchModal};

pub struct CategorySearchItem {
    budget_index: usize,
    name: String,
}

impl SearchItem for CategorySearchItem {
    fn search_score(&self, query: &str) -> Option<u32> {
        fuzzy_score(query, &self.name)
    }

    fn to_list_item(&self) -> ListItem<'static> {
        ListItem::new(Line::from(self.name.clone()))
    }

    fn original_index(&self) -> usize {
        self.budget_index
    }
}

pub struct CategorySearchModal(SearchModal<CategorySearchItem>);

impl CategorySearchModal {
    pub fn new(budget_items: &[BudgetItem]) -> Self {
        let items: Vec<CategorySearchItem> = budget_items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| match item {
                BudgetItem::Category(sum) => Some(CategorySearchItem {
                    budget_index: i,
                    name: sum.category.clone(),
                }),
                BudgetItem::Header(..) => None,
            })
            .collect();
        Self(SearchModal::new(
            items,
            " Search Categories ",
            50,
            20,
            " Type to search | Enter: jump | Esc: cancel",
            Action::JumpToCategory,
        ))
    }
}

impl Modal for CategorySearchModal {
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
    use crate::components::budget::{CategorySum, ObligationStatus};
    use crossterm::event::KeyCode;
    use rust_decimal::Decimal;

    fn make_category_sum(name: &str) -> CategorySum {
        CategorySum {
            category: name.to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        }
    }

    #[test]
    fn test_new_empty() {
        let modal = CategorySearchModal::new(&[]);
        assert!(modal.0.filtered().is_empty());
        assert!(modal.0.selected().is_none());
    }

    #[test]
    fn test_new_with_categories() {
        let items = vec![
            BudgetItem::Category(make_category_sum("Food")),
            BudgetItem::Header("Section".to_string(), None, ObligationStatus::Hidden),
            BudgetItem::Category(make_category_sum("Transport")),
        ];
        let modal = CategorySearchModal::new(&items);
        assert_eq!(modal.0.items().len(), 2);
        assert_eq!(modal.0.filtered().len(), 2);
        assert_eq!(modal.0.selected(), Some(0));
    }

    #[test]
    fn test_filter_by_name() {
        let items = vec![
            BudgetItem::Category(make_category_sum("Groceries")),
            BudgetItem::Category(make_category_sum("Transport")),
            BudgetItem::Category(make_category_sum("Gas")),
        ];
        let mut modal = CategorySearchModal::new(&items);
        modal.0.set_query("trans");
        assert_eq!(modal.0.filtered().len(), 1);
        assert_eq!(modal.0.items()[modal.0.filtered()[0]].name, "Transport");
    }

    #[test]
    fn test_navigation() {
        let items = vec![
            BudgetItem::Category(make_category_sum("A")),
            BudgetItem::Category(make_category_sum("B")),
            BudgetItem::Category(make_category_sum("C")),
        ];
        let mut modal = CategorySearchModal::new(&items);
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
    fn test_selected_returns_budget_index() {
        let items = vec![
            BudgetItem::Header("Header".to_string(), None, ObligationStatus::Hidden),
            BudgetItem::Category(make_category_sum("Food")),
            BudgetItem::Category(make_category_sum("Transport")),
        ];
        let mut modal = CategorySearchModal::new(&items);
        assert_eq!(modal.0.selected_original_index(), Some(1));
        modal.0.nav_next();
        assert_eq!(modal.0.selected_original_index(), Some(2));
    }

    #[test]
    fn test_enter_returns_jump_action() {
        let items = vec![
            BudgetItem::Header("Header".to_string(), None, ObligationStatus::Hidden),
            BudgetItem::Category(make_category_sum("Food")),
        ];
        let mut modal = CategorySearchModal::new(&items);
        let result = modal.handle_key(KeyEvent::from(KeyCode::Enter), &crate::app::dummy_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::JumpToCategory(1))
        ));
    }

    #[test]
    fn test_esc_closes() {
        let mut modal = CategorySearchModal::new(&[]);
        let result = modal.handle_key(KeyEvent::from(KeyCode::Esc), &crate::app::dummy_state());
        assert!(matches!(result, ModalResult::Close));
    }
}
