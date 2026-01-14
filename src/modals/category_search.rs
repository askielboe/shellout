use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::Line,
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::action::Action;
use crate::components::budget::BudgetItem;
use crate::input::TextInput;
use crate::picker::fuzzy_score;
use crate::state::AppState;

use super::{Modal, ModalResult};

pub struct CategorySearchModal {
    input: TextInput,
    items: Vec<(usize, String)>,
    filtered: Vec<usize>,
    list_state: ListState,
}

impl CategorySearchModal {
    pub fn new(budget_items: &[BudgetItem]) -> Self {
        let items: Vec<(usize, String)> = budget_items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| match item {
                BudgetItem::Category(sum) => Some((i, sum.category.clone())),
                BudgetItem::Header(_) => None,
            })
            .collect();
        let filtered: Vec<usize> = (0..items.len()).collect();
        let mut list_state = ListState::default();
        if !filtered.is_empty() {
            list_state.select(Some(0));
        }
        Self {
            input: TextInput::default(),
            items,
            filtered,
            list_state,
        }
    }

    fn update_filter(&mut self) {
        let query = &self.input.text;
        if query.is_empty() {
            self.filtered = (0..self.items.len()).collect();
            if self.filtered.is_empty() {
                self.list_state.select(None);
            } else {
                self.list_state.select(Some(0));
            }
            return;
        }
        let mut scored: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, (_, name))| fuzzy_score(query, name).map(|s| (i, s)))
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

    fn selected_budget_index(&self) -> Option<usize> {
        self.list_state.selected().and_then(|i| {
            self.filtered
                .get(i)
                .and_then(|&idx| self.items.get(idx).map(|(budget_idx, _)| *budget_idx))
        })
    }
}

impl Modal for CategorySearchModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Enter => {
                if let Some(idx) = self.selected_budget_index() {
                    ModalResult::Action(Action::JumpToCategory(idx))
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
        let popup_width = 50.min(area.width.saturating_sub(4));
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
            .title(" Search Categories ")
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
            .filter_map(|&i| self.items.get(i))
            .map(|(_, name)| ListItem::new(Line::from(name.as_str())))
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
    use crate::components::budget::CategorySum;
    use rust_decimal::Decimal;

    fn make_category_sum(name: &str) -> CategorySum {
        CategorySum {
            category: name.to_string(),
            income: Decimal::ZERO,
            spending: Decimal::ZERO,
            allowance: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            assignment_status: Default::default(),
        }
    }

    #[test]
    fn test_new_empty() {
        let modal = CategorySearchModal::new(&[]);
        assert!(modal.filtered.is_empty());
        assert!(modal.list_state.selected().is_none());
    }

    #[test]
    fn test_new_with_categories() {
        let items = vec![
            BudgetItem::Category(make_category_sum("Food")),
            BudgetItem::Header("Section".to_string()),
            BudgetItem::Category(make_category_sum("Transport")),
        ];
        let modal = CategorySearchModal::new(&items);
        assert_eq!(modal.items.len(), 2);
        assert_eq!(modal.filtered.len(), 2);
        assert_eq!(modal.list_state.selected(), Some(0));
    }

    #[test]
    fn test_filter_by_name() {
        let items = vec![
            BudgetItem::Category(make_category_sum("Groceries")),
            BudgetItem::Category(make_category_sum("Transport")),
            BudgetItem::Category(make_category_sum("Gas")),
        ];
        let mut modal = CategorySearchModal::new(&items);
        modal.input.text = "trans".to_string();
        modal.update_filter();
        assert_eq!(modal.filtered.len(), 1);
        assert_eq!(modal.items[modal.filtered[0]].1, "Transport");
    }

    #[test]
    fn test_navigation() {
        let items = vec![
            BudgetItem::Category(make_category_sum("A")),
            BudgetItem::Category(make_category_sum("B")),
            BudgetItem::Category(make_category_sum("C")),
        ];
        let mut modal = CategorySearchModal::new(&items);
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
    fn test_selected_returns_budget_index() {
        let items = vec![
            BudgetItem::Header("Header".to_string()),
            BudgetItem::Category(make_category_sum("Food")),
            BudgetItem::Category(make_category_sum("Transport")),
        ];
        let mut modal = CategorySearchModal::new(&items);
        assert_eq!(modal.selected_budget_index(), Some(1));
        modal.next();
        assert_eq!(modal.selected_budget_index(), Some(2));
    }

    #[test]
    fn test_enter_returns_jump_action() {
        let items = vec![
            BudgetItem::Header("Header".to_string()),
            BudgetItem::Category(make_category_sum("Food")),
        ];
        let mut modal = CategorySearchModal::new(&items);
        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Enter),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Action(Action::JumpToCategory(1))));
    }

    #[test]
    fn test_esc_closes() {
        let mut modal = CategorySearchModal::new(&[]);
        let result = modal.handle_key(
            KeyEvent::from(KeyCode::Esc),
            &crate::app::dummy_state(),
        );
        assert!(matches!(result, ModalResult::Close));
    }
}
