use ratatui::{
    layout::{Constraint, Rect},
    style::{Color, Modifier, Style, Stylize},
    widgets::{Block, Borders, Cell, Row, Scrollbar, ScrollbarOrientation, Table},
    Frame,
};
use rust_decimal::Decimal;

use crate::navigation::TableNavigator;
use crate::state::AppState;
use crate::utils::truncate;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum SelectionMode {
    #[default]
    Normal,
    Visual { anchor: usize },
}

pub struct TransactionsView {
    nav: TableNavigator,
    selection_mode: SelectionMode,
    pub budget_start_date: Option<String>,
}

impl TransactionsView {
    pub fn new(count: usize) -> Self {
        Self {
            nav: TableNavigator::new(count),
            selection_mode: SelectionMode::Normal,
            budget_start_date: None,
        }
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.nav.selected()
    }

    pub fn update_count(&mut self, count: usize) {
        self.nav.update_len(count);
        self.selection_mode = SelectionMode::Normal;
    }

    pub fn enter_visual_mode(&mut self) {
        if let Some(idx) = self.nav.selected() {
            self.selection_mode = SelectionMode::Visual { anchor: idx };
        }
    }

    pub fn exit_visual_mode(&mut self) {
        self.selection_mode = SelectionMode::Normal;
    }

    pub fn is_visual_mode(&self) -> bool {
        matches!(self.selection_mode, SelectionMode::Visual { .. })
    }

    pub fn selected_range(&self) -> Option<(usize, usize)> {
        match self.selection_mode {
            SelectionMode::Normal => self.nav.selected().map(|i| (i, i)),
            SelectionMode::Visual { anchor } => self.nav.selected().map(|cursor| {
                (anchor.min(cursor), anchor.max(cursor))
            }),
        }
    }

    pub fn navigate_down(&mut self) {
        self.nav.next();
    }

    pub fn navigate_up(&mut self) {
        self.nav.previous();
    }

    pub fn page_down(&mut self, page_size: usize) {
        self.nav.page_down(page_size);
    }

    pub fn page_up(&mut self, page_size: usize) {
        self.nav.page_up(page_size);
    }

    pub fn home(&mut self) {
        self.nav.home();
    }

    pub fn end(&mut self) {
        self.nav.end();
    }

    pub fn select(&mut self, index: usize) {
        self.nav.select(Some(index));
    }

    pub fn center(&mut self) {
        self.nav.center(20);
    }
}

impl super::Component for TransactionsView {
    fn render(&mut self, frame: &mut Frame, area: Rect, state: &AppState, focused: bool) {
        let viewport_height = area.height.saturating_sub(3) as usize;
        self.nav.set_viewport_height(viewport_height);

        let border_style = if focused {
            Style::new()
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let header = Row::new(vec![
            Cell::from(""),
            Cell::from(""),
            Cell::from("Date"),
            Cell::from("Payee"),
            Cell::from("Category"),
            Cell::from("Amount"),
            Cell::from("Balance"),
            Cell::from("Account"),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let selection_range = self.selected_range();

        let rows: Vec<Row> = state.visible_transactions().enumerate().map(|(idx, t)| {
            let date = t.date.split('T').next().unwrap_or(&t.date);
            let is_before_cutoff = self.budget_start_date.as_ref()
                .map(|start| t.date.as_str() < start.as_str())
                .unwrap_or(false);

            let amount_style = if is_before_cutoff {
                Style::new().fg(Color::DarkGray)
            } else if t.amount < Decimal::ZERO {
                Style::new().fg(Color::Red)
            } else {
                Style::new().fg(Color::Green)
            };

            let status_cell = if t.reconciled {
                Cell::from("🔒").style(Style::new().fg(Color::DarkGray))
            } else if t.cleared {
                Cell::from("✓").style(if is_before_cutoff { Style::new().fg(Color::DarkGray) } else { Style::new().fg(Color::Green) })
            } else {
                Cell::from(" ")
            };

            let next_month_cell = if t.next_month {
                Cell::from("→").style(if is_before_cutoff { Style::new().fg(Color::DarkGray) } else { Style::new().fg(Color::Cyan) })
            } else {
                Cell::from(" ")
            };

            let base_style = if is_before_cutoff {
                Style::new().fg(Color::DarkGray)
            } else {
                Style::new()
            };

            let row = Row::new(vec![
                status_cell,
                next_month_cell,
                Cell::from(date.to_string()).style(base_style),
                Cell::from(t.description.clone()).style(base_style),
                Cell::from(t.display_category().to_string()).style(base_style),
                Cell::from(format!("{:>10.2} {}", t.amount, t.currency)).style(amount_style),
                Cell::from(format!("{:>12.2}", t.balance)).style(base_style),
                Cell::from(truncate(&t.account_name, 20)).style(base_style),
            ]);

            if let Some((start, end)) = selection_range {
                if self.is_visual_mode() && idx >= start && idx <= end && Some(idx) != self.nav.selected() {
                    row.style(Style::new().bg(Color::DarkGray))
                } else {
                    row
                }
            } else {
                row
            }
        }).collect();

        let widths = [
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(12),
            Constraint::Fill(3),
            Constraint::Fill(2),
            Constraint::Length(18),
            Constraint::Length(14),
            Constraint::Length(22),
        ];

        let title = if let Some((start, end)) = selection_range {
            if self.is_visual_mode() {
                format!(" Transactions ({} selected) ", end - start + 1)
            } else {
                format!(" Transactions ({}) ", state.filtered_indices.len())
            }
        } else {
            format!(" Transactions ({}) ", state.filtered_indices.len())
        };

        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(border_style)
                    .title(title)
                    .title_style(Style::new().bold()),
            );

        frame.render_stateful_widget(table, area, &mut self.nav.table_state);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: area.right().saturating_sub(1),
            y: area.y + 1,
            width: 1,
            height: area.height.saturating_sub(2),
        };

        frame.render_stateful_widget(scrollbar, scrollbar_area, &mut self.nav.scroll_state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_empty() {
        let view = TransactionsView::new(0);
        assert_eq!(view.selected_index(), None);
    }

    #[test]
    fn test_new_with_items() {
        let view = TransactionsView::new(5);
        assert_eq!(view.selected_index(), Some(0));
    }

    #[test]
    fn test_navigate_down() {
        let mut view = TransactionsView::new(5);
        view.navigate_down();
        assert_eq!(view.selected_index(), Some(1));
        view.navigate_down();
        assert_eq!(view.selected_index(), Some(2));
    }

    #[test]
    fn test_navigate_up() {
        let mut view = TransactionsView::new(5);
        view.navigate_down();
        view.navigate_down();
        view.navigate_up();
        assert_eq!(view.selected_index(), Some(1));
    }

    #[test]
    fn test_navigate_at_boundaries() {
        let mut view = TransactionsView::new(3);
        view.navigate_up();
        assert_eq!(view.selected_index(), Some(0));

        view.navigate_down();
        view.navigate_down();
        view.navigate_down();
        assert_eq!(view.selected_index(), Some(2));
    }

    #[test]
    fn test_page_navigation() {
        let mut view = TransactionsView::new(30);
        view.page_down(10);
        assert_eq!(view.selected_index(), Some(10));

        view.page_up(5);
        assert_eq!(view.selected_index(), Some(5));
    }

    #[test]
    fn test_home_end() {
        let mut view = TransactionsView::new(20);
        view.navigate_down();
        view.navigate_down();
        view.navigate_down();

        view.home();
        assert_eq!(view.selected_index(), Some(0));

        view.end();
        assert_eq!(view.selected_index(), Some(19));
    }

    #[test]
    fn test_update_count_shrink() {
        let mut view = TransactionsView::new(10);
        view.navigate_down();
        view.navigate_down();
        view.navigate_down();
        assert_eq!(view.selected_index(), Some(3));

        view.update_count(2);
        assert_eq!(view.selected_index(), Some(0));
    }

    #[test]
    fn test_update_count_to_zero() {
        let mut view = TransactionsView::new(5);
        view.update_count(0);
        assert_eq!(view.selected_index(), None);
    }

    #[test]
    fn test_update_count_keeps_selection() {
        let mut view = TransactionsView::new(10);
        view.navigate_down();
        view.navigate_down();
        assert_eq!(view.selected_index(), Some(2));

        view.update_count(20);
        assert_eq!(view.selected_index(), Some(2));
    }

    #[test]
    fn test_visual_mode_enter_exit() {
        let mut view = TransactionsView::new(10);
        assert!(!view.is_visual_mode());

        view.enter_visual_mode();
        assert!(view.is_visual_mode());

        view.exit_visual_mode();
        assert!(!view.is_visual_mode());
    }

    #[test]
    fn test_visual_mode_selected_range() {
        let mut view = TransactionsView::new(10);

        assert_eq!(view.selected_range(), Some((0, 0)));

        view.enter_visual_mode();
        assert_eq!(view.selected_range(), Some((0, 0)));

        view.navigate_down();
        view.navigate_down();
        assert_eq!(view.selected_range(), Some((0, 2)));

        view.exit_visual_mode();
        assert_eq!(view.selected_range(), Some((2, 2)));
    }

    #[test]
    fn test_visual_mode_anchor_below_cursor() {
        let mut view = TransactionsView::new(10);
        view.navigate_down();
        view.navigate_down();
        view.navigate_down();
        view.enter_visual_mode();

        view.navigate_up();
        view.navigate_up();
        assert_eq!(view.selected_range(), Some((1, 3)));
    }

    #[test]
    fn test_update_count_exits_visual_mode() {
        let mut view = TransactionsView::new(10);
        view.enter_visual_mode();
        assert!(view.is_visual_mode());

        view.update_count(5);
        assert!(!view.is_visual_mode());
    }

    #[test]
    fn test_visual_mode_empty_list() {
        let mut view = TransactionsView::new(0);
        view.enter_visual_mode();
        assert!(!view.is_visual_mode());
        assert_eq!(view.selected_range(), None);
    }
}
