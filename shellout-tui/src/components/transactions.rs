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
mod tests;
