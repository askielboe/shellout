use ratatui::{
    Frame,
    layout::{Constraint, Rect},
    style::{Color, Modifier, Style, Stylize},
    widgets::{Block, BorderType, Borders, Cell, Row, Scrollbar, ScrollbarOrientation, Table},
};
use rust_decimal::Decimal;
use unicode_width::UnicodeWidthStr;

use crate::models::Transaction;
use crate::navigation::{ListNavigable, TableNavigator};
use crate::state::AppState;
use crate::utils::truncate;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum SelectionMode {
    #[default]
    Normal,
    Visual {
        anchor: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum TransactionSortColumn {
    #[default]
    Date,
    Payee,
    Category,
    Amount,
    Balance,
    Account,
}

impl TransactionSortColumn {
    pub fn next(&self) -> Self {
        match self {
            Self::Date => Self::Payee,
            Self::Payee => Self::Category,
            Self::Category => Self::Amount,
            Self::Amount => Self::Balance,
            Self::Balance => Self::Account,
            Self::Account => Self::Date,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct ColumnVisibility {
    pub status: bool,
    pub next_month: bool,
    pub notes: bool,
    pub date: bool,
    pub payee: bool,
    pub category: bool,
    pub amount: bool,
    pub balance: bool,
    pub account: bool,
}

impl ColumnVisibility {
    pub fn all() -> Self {
        Self {
            status: true,
            next_month: true,
            notes: true,
            date: true,
            payee: true,
            category: true,
            amount: true,
            balance: true,
            account: true,
        }
    }

    pub fn compact() -> Self {
        Self {
            status: true,
            next_month: true,
            notes: true,
            date: true,
            payee: true,
            category: false,
            amount: true,
            balance: false,
            account: false,
        }
    }
}

pub struct TransactionsView {
    nav: TableNavigator,
    selection_mode: SelectionMode,
    pub budget_start_date: Option<String>,
    /// When set, transactions dated in this month with next_month=true will be greyed out
    pub current_month: Option<String>,
    pub columns: ColumnVisibility,
    pub title: Option<String>,
    pub sort_column: TransactionSortColumn,
    pub sort_ascending: bool,
    sorted_indices: Vec<usize>,
}

impl TransactionsView {
    pub fn new(count: usize) -> Self {
        Self {
            nav: TableNavigator::new(count),
            selection_mode: SelectionMode::Normal,
            budget_start_date: None,
            current_month: None,
            columns: ColumnVisibility::all(),
            title: None,
            sort_column: TransactionSortColumn::Date,
            sort_ascending: false,
            sorted_indices: (0..count).collect(),
        }
    }

    pub fn with_columns(mut self, columns: ColumnVisibility) -> Self {
        self.columns = columns;
        self
    }

    pub fn set_title(&mut self, title: String) {
        self.title = Some(title);
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.nav.selected()
    }

    pub fn update_count(&mut self, count: usize) {
        let old_count = self.nav.len();
        self.nav.update_len(count);
        if count != old_count {
            self.selection_mode = SelectionMode::Normal;
            self.sorted_indices = (0..count).collect();
        }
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
            SelectionMode::Visual { anchor } => self
                .nav
                .selected()
                .map(|cursor| (anchor.min(cursor), anchor.max(cursor))),
        }
    }

    pub fn select(&mut self, index: usize) {
        self.nav.select(Some(index));
    }

    pub fn scroll_offset(&self) -> usize {
        self.nav.table_state.offset()
    }

    pub fn set_scroll_offset(&mut self, offset: usize) {
        *self.nav.table_state.offset_mut() = offset;
    }

    pub fn item_count(&self) -> usize {
        self.nav.len()
    }

    pub fn handle_mouse_scroll(&mut self, delta: i16) {
        self.nav.scroll_viewport(delta);
    }

    pub fn handle_mouse_click(&mut self, index: usize) {
        self.nav.select(Some(index));
    }

    pub fn cycle_sort(&mut self, column: TransactionSortColumn) {
        if self.sort_column == column {
            self.sort_ascending = !self.sort_ascending;
        } else {
            self.sort_column = column;
            self.sort_ascending = matches!(
                column,
                TransactionSortColumn::Payee
                    | TransactionSortColumn::Category
                    | TransactionSortColumn::Account
            );
        }
    }

    pub fn update_sorted_indices(&mut self, transactions: &[&Transaction]) {
        let mut indices: Vec<usize> = (0..transactions.len()).collect();

        indices.sort_by(|&a, &b| {
            let ta = &transactions[a];
            let tb = &transactions[b];

            let cmp = match self.sort_column {
                TransactionSortColumn::Date => ta.date.cmp(&tb.date),
                TransactionSortColumn::Payee => ta
                    .description
                    .to_lowercase()
                    .cmp(&tb.description.to_lowercase()),
                TransactionSortColumn::Category => ta
                    .display_category()
                    .to_lowercase()
                    .cmp(&tb.display_category().to_lowercase()),
                TransactionSortColumn::Amount => ta.amount.cmp(&tb.amount),
                TransactionSortColumn::Balance => ta.balance.cmp(&tb.balance),
                TransactionSortColumn::Account => ta
                    .account_name
                    .to_lowercase()
                    .cmp(&tb.account_name.to_lowercase()),
            };

            if self.sort_ascending {
                cmp
            } else {
                cmp.reverse()
            }
        });

        self.sorted_indices = indices;
    }

    pub fn sorted_index(&self, display_row: usize) -> Option<usize> {
        self.sorted_indices.get(display_row).copied()
    }

    /// Returns the display row that shows the transaction at the given filtered position.
    /// This is the reverse of `sorted_index`.
    pub fn find_display_row_for_filtered_pos(&self, filtered_pos: usize) -> Option<usize> {
        self.sorted_indices
            .iter()
            .position(|&idx| idx == filtered_pos)
    }
}

impl ListNavigable for TransactionsView {
    fn navigate_down(&mut self) {
        self.nav.next();
    }

    fn navigate_up(&mut self) {
        self.nav.previous();
    }

    fn page_down(&mut self, page_size: usize) {
        self.nav.page_down(page_size);
    }

    fn page_up(&mut self, page_size: usize) {
        self.nav.page_up(page_size);
    }

    fn home(&mut self) {
        self.nav.home();
    }

    fn end(&mut self) {
        self.nav.end();
    }

    fn center(&mut self) {
        self.nav.center(20);
    }
}

impl super::Component for TransactionsView {
    fn render(&mut self, frame: &mut Frame, area: Rect, state: &AppState, focused: bool) {
        let viewport_height = area.height.saturating_sub(3) as usize;
        self.nav.set_viewport_height(viewport_height);

        let (border_style, border_type) = if focused {
            (Style::new().fg(Color::Cyan), BorderType::Double)
        } else {
            (Style::new().fg(Color::DarkGray), BorderType::Plain)
        };

        let cols = &self.columns;
        let sort_indicator = if self.sort_ascending { " ▲" } else { " ▼" };

        let header_with_sort = |name: &str, col: TransactionSortColumn| -> String {
            if self.sort_column == col {
                format!("{}{}", name, sort_indicator)
            } else {
                name.to_string()
            }
        };

        let (max_payee, max_category, max_account) = {
            let transactions = state.visible_transactions();
            let mut max_p = 5_u16;
            let mut max_c = 8_u16;
            let mut max_a = 7_u16;
            for t in transactions {
                max_p = max_p.max(t.description.width() as u16);
                max_c = max_c.max(t.display_category().width() as u16);
                max_a = max_a.max(t.account_name.width() as u16);
            }
            (max_p, max_c, max_a)
        };

        let mut header_cells = Vec::new();
        let mut widths = Vec::new();

        if cols.status {
            header_cells.push(Cell::from(""));
            widths.push(Constraint::Length(2));
        }
        if cols.next_month {
            header_cells.push(Cell::from(""));
            widths.push(Constraint::Length(2));
        }
        if cols.notes {
            header_cells.push(Cell::from(""));
            widths.push(Constraint::Length(2));
        }
        if cols.date {
            header_cells.push(Cell::from(header_with_sort(
                "Date",
                TransactionSortColumn::Date,
            )));
            widths.push(Constraint::Length(12));
        }
        if cols.payee {
            header_cells.push(Cell::from(header_with_sort(
                "Payee",
                TransactionSortColumn::Payee,
            )));
            widths.push(Constraint::Fill(max_payee));
        }
        if cols.category {
            header_cells.push(Cell::from(header_with_sort(
                "Category",
                TransactionSortColumn::Category,
            )));
            widths.push(Constraint::Fill(max_category));
        }
        if cols.amount {
            header_cells.push(Cell::from(format!(
                "{:>10}",
                header_with_sort("Amount", TransactionSortColumn::Amount)
            )));
            widths.push(Constraint::Length(18));
        }
        if cols.balance {
            header_cells.push(Cell::from(format!(
                "{:>12}",
                header_with_sort("Balance", TransactionSortColumn::Balance)
            )));
            widths.push(Constraint::Length(14));
        }
        if cols.account {
            header_cells.push(Cell::from(header_with_sort(
                "Account",
                TransactionSortColumn::Account,
            )));
            widths.push(Constraint::Fill(max_account));
        }

        let header = Row::new(header_cells)
            .style(Style::new().bold().fg(Color::Yellow))
            .height(1);

        let selection_range = self.selected_range();
        let visible: Vec<&Transaction> = state.visible_transactions().collect();

        let rows: Vec<Row> = self
            .sorted_indices
            .iter()
            .enumerate()
            .filter_map(|(display_idx, &filtered_idx)| {
                visible.get(filtered_idx).map(|t| (display_idx, *t))
            })
            .map(|(idx, t)| {
                let date = t.date.split('T').next().unwrap_or(&t.date);
                let is_before_cutoff = self
                    .budget_start_date
                    .as_ref()
                    .map(|start| t.date.as_str() < start.as_str())
                    .unwrap_or(false);

                // Grey out transactions dated in current month that are moved to next month
                let is_moved_to_next_month = self
                    .current_month
                    .as_ref()
                    .map(|month| t.next_month && t.date.get(0..7) == Some(month.as_str()))
                    .unwrap_or(false);

                let should_grey_out = is_before_cutoff || is_moved_to_next_month;

                let amount_style = if should_grey_out {
                    Style::new().fg(Color::DarkGray)
                } else if t.amount < Decimal::ZERO {
                    Style::new().fg(Color::Red)
                } else {
                    Style::new().fg(Color::Green)
                };

                let base_style = if should_grey_out {
                    Style::new().fg(Color::DarkGray)
                } else {
                    Style::new()
                };

                let mut cells = Vec::new();

                if cols.status {
                    let status_cell = if t.cleared {
                        Cell::from("✓").style(if should_grey_out {
                            Style::new().fg(Color::DarkGray)
                        } else {
                            Style::new().fg(Color::Green)
                        })
                    } else {
                        Cell::from(" ")
                    };
                    cells.push(status_cell);
                }
                if cols.next_month {
                    let next_month_cell = if t.next_month {
                        Cell::from("→").style(if should_grey_out {
                            Style::new().fg(Color::DarkGray)
                        } else {
                            Style::new().fg(Color::Cyan)
                        })
                    } else {
                        Cell::from(" ")
                    };
                    cells.push(next_month_cell);
                }
                if cols.notes {
                    let notes_cell = if t.notes.is_some() {
                        Cell::from("*").style(if should_grey_out {
                            Style::new().fg(Color::DarkGray)
                        } else {
                            Style::new().fg(Color::Cyan)
                        })
                    } else {
                        Cell::from(" ")
                    };
                    cells.push(notes_cell);
                }
                if cols.date {
                    cells.push(Cell::from(date.to_string()).style(base_style));
                }
                if cols.payee {
                    cells.push(Cell::from(t.description.clone()).style(base_style));
                }
                if cols.category {
                    cells.push(Cell::from(t.display_category().to_string()).style(base_style));
                }
                if cols.amount {
                    cells.push(
                        Cell::from(format!("{:>10.2} {}", t.amount, t.currency))
                            .style(amount_style),
                    );
                }
                if cols.balance {
                    cells.push(Cell::from(format!("{:>12.2}", t.balance)).style(base_style));
                }
                if cols.account {
                    cells.push(Cell::from(truncate(&t.account_name, 20)).style(base_style));
                }

                let row = Row::new(cells);

                if let Some((start, end)) = selection_range {
                    if self.is_visual_mode()
                        && idx >= start
                        && idx <= end
                        && Some(idx) != self.nav.selected()
                    {
                        row.style(Style::new().bg(Color::DarkGray))
                    } else {
                        row
                    }
                } else {
                    row
                }
            })
            .collect();

        let title = if let Some(ref custom_title) = self.title {
            format!(" {} ", custom_title)
        } else if let Some((start, end)) = selection_range {
            if self.is_visual_mode() {
                format!(" Transactions ({} selected) ", end - start + 1)
            } else {
                format!(" Transactions ({}) ", state.filtered_indices.len())
            }
        } else {
            format!(" Transactions ({}) ", state.filtered_indices.len())
        };

        let highlight_style = if focused {
            Style::new()
                .add_modifier(Modifier::REVERSED)
                .fg(Color::Cyan)
        } else {
            Style::new()
        };

        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(highlight_style)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(border_type)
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
    fn test_update_count_exits_visual_mode_on_change() {
        let mut view = TransactionsView::new(10);
        view.enter_visual_mode();
        assert!(view.is_visual_mode());

        view.update_count(5);
        assert!(!view.is_visual_mode());
    }

    #[test]
    fn test_update_count_preserves_visual_mode_when_unchanged() {
        let mut view = TransactionsView::new(10);
        view.enter_visual_mode();
        assert!(view.is_visual_mode());

        view.update_count(10);
        assert!(view.is_visual_mode());
    }

    #[test]
    fn test_update_count_resets_sorted_indices() {
        let mut view = TransactionsView::new(0);
        assert!(view.sorted_indices.is_empty());

        view.update_count(5);
        assert_eq!(view.sorted_indices, vec![0, 1, 2, 3, 4]);

        view.update_count(3);
        assert_eq!(view.sorted_indices, vec![0, 1, 2]);
    }

    #[test]
    fn test_sorted_indices_valid_for_iteration_after_update_count() {
        let mut view = TransactionsView::new(0);

        view.update_count(3);

        let items = ["a", "b", "c"];
        let rendered: Vec<_> = view
            .sorted_indices
            .iter()
            .filter_map(|&idx| items.get(idx))
            .collect();

        assert_eq!(rendered.len(), 3);
    }

    #[test]
    fn test_visual_mode_empty_list() {
        let mut view = TransactionsView::new(0);
        view.enter_visual_mode();
        assert!(!view.is_visual_mode());
        assert_eq!(view.selected_range(), None);
    }

    #[test]
    fn test_cycle_sort_same_column_toggles_direction() {
        let mut view = TransactionsView::new(5);
        assert_eq!(view.sort_column, TransactionSortColumn::Date);
        assert!(!view.sort_ascending);

        view.cycle_sort(TransactionSortColumn::Date);
        assert_eq!(view.sort_column, TransactionSortColumn::Date);
        assert!(view.sort_ascending);

        view.cycle_sort(TransactionSortColumn::Date);
        assert!(!view.sort_ascending);
    }

    #[test]
    fn test_cycle_sort_different_column_changes_column() {
        let mut view = TransactionsView::new(5);
        assert_eq!(view.sort_column, TransactionSortColumn::Date);

        view.cycle_sort(TransactionSortColumn::Amount);
        assert_eq!(view.sort_column, TransactionSortColumn::Amount);
        assert!(!view.sort_ascending);
    }

    #[test]
    fn test_cycle_sort_text_columns_default_ascending() {
        let mut view = TransactionsView::new(5);

        view.cycle_sort(TransactionSortColumn::Payee);
        assert!(view.sort_ascending);

        view.cycle_sort(TransactionSortColumn::Category);
        assert!(view.sort_ascending);

        view.cycle_sort(TransactionSortColumn::Account);
        assert!(view.sort_ascending);
    }

    #[test]
    fn test_cycle_sort_numeric_columns_default_descending() {
        let mut view = TransactionsView::new(5);

        view.cycle_sort(TransactionSortColumn::Amount);
        assert!(!view.sort_ascending);

        view.cycle_sort(TransactionSortColumn::Balance);
        assert!(!view.sort_ascending);

        view.cycle_sort(TransactionSortColumn::Date);
        assert!(!view.sort_ascending);
    }

    #[test]
    fn test_sort_column_next_cycles_through_all() {
        let col = TransactionSortColumn::Date;
        let col = col.next();
        assert_eq!(col, TransactionSortColumn::Payee);
        let col = col.next();
        assert_eq!(col, TransactionSortColumn::Category);
        let col = col.next();
        assert_eq!(col, TransactionSortColumn::Amount);
        let col = col.next();
        assert_eq!(col, TransactionSortColumn::Balance);
        let col = col.next();
        assert_eq!(col, TransactionSortColumn::Account);
        let col = col.next();
        assert_eq!(col, TransactionSortColumn::Date);
    }

    #[test]
    fn test_update_sorted_indices_by_date() {
        use crate::test_utils::TestTransaction;
        use rust_decimal_macros::dec;

        let t1 = TestTransaction::new()
            .id("1")
            .date("2025-01-01")
            .amount(dec!(-100))
            .build();
        let t2 = TestTransaction::new()
            .id("2")
            .date("2025-01-03")
            .amount(dec!(-200))
            .build();
        let t3 = TestTransaction::new()
            .id("3")
            .date("2025-01-02")
            .amount(dec!(-150))
            .build();

        let transactions: Vec<&Transaction> = vec![&t1, &t2, &t3];
        let mut view = TransactionsView::new(3);

        view.sort_column = TransactionSortColumn::Date;
        view.sort_ascending = true;
        view.update_sorted_indices(&transactions);
        assert_eq!(view.sorted_indices, vec![0, 2, 1]);

        view.sort_ascending = false;
        view.update_sorted_indices(&transactions);
        assert_eq!(view.sorted_indices, vec![1, 2, 0]);
    }

    #[test]
    fn test_update_sorted_indices_by_amount() {
        use crate::test_utils::TestTransaction;
        use rust_decimal_macros::dec;

        let t1 = TestTransaction::new().id("1").amount(dec!(-100)).build();
        let t2 = TestTransaction::new().id("2").amount(dec!(-300)).build();
        let t3 = TestTransaction::new().id("3").amount(dec!(-200)).build();

        let transactions: Vec<&Transaction> = vec![&t1, &t2, &t3];
        let mut view = TransactionsView::new(3);

        view.sort_column = TransactionSortColumn::Amount;
        view.sort_ascending = true;
        view.update_sorted_indices(&transactions);
        assert_eq!(view.sorted_indices, vec![1, 2, 0]);

        view.sort_ascending = false;
        view.update_sorted_indices(&transactions);
        assert_eq!(view.sorted_indices, vec![0, 2, 1]);
    }

    #[test]
    fn test_update_sorted_indices_by_payee_case_insensitive() {
        use crate::test_utils::TestTransaction;

        let t1 = TestTransaction::new().id("1").description("Zebra").build();
        let t2 = TestTransaction::new().id("2").description("apple").build();
        let t3 = TestTransaction::new().id("3").description("Banana").build();

        let transactions: Vec<&Transaction> = vec![&t1, &t2, &t3];
        let mut view = TransactionsView::new(3);

        view.sort_column = TransactionSortColumn::Payee;
        view.sort_ascending = true;
        view.update_sorted_indices(&transactions);
        assert_eq!(view.sorted_indices, vec![1, 2, 0]);
    }

    #[test]
    fn test_sorted_index_returns_correct_mapping() {
        let mut view = TransactionsView::new(3);
        view.sorted_indices = vec![2, 0, 1];

        assert_eq!(view.sorted_index(0), Some(2));
        assert_eq!(view.sorted_index(1), Some(0));
        assert_eq!(view.sorted_index(2), Some(1));
        assert_eq!(view.sorted_index(3), None);
    }

    #[test]
    fn test_find_display_row_for_filtered_pos() {
        let mut view = TransactionsView::new(3);
        view.sorted_indices = vec![2, 0, 1]; // display row 0 shows filtered[2], row 1 shows filtered[0], etc.

        // Find which display row shows filtered position 0 -> should be display row 1
        assert_eq!(view.find_display_row_for_filtered_pos(0), Some(1));
        // Find which display row shows filtered position 1 -> should be display row 2
        assert_eq!(view.find_display_row_for_filtered_pos(1), Some(2));
        // Find which display row shows filtered position 2 -> should be display row 0
        assert_eq!(view.find_display_row_for_filtered_pos(2), Some(0));
        // Filtered position 3 doesn't exist
        assert_eq!(view.find_display_row_for_filtered_pos(3), None);
    }

    #[test]
    fn test_sorted_indices_empty_list() {
        use crate::models::Transaction;

        let transactions: Vec<&Transaction> = vec![];
        let mut view = TransactionsView::new(0);

        view.update_sorted_indices(&transactions);
        assert!(view.sorted_indices.is_empty());
    }
}
