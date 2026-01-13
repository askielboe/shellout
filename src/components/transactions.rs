use ratatui::{
    layout::{Constraint, Rect},
    style::{Color, Modifier, Style, Stylize},
    widgets::{Block, Borders, Cell, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, TableState},
    Frame,
};
use rust_decimal::Decimal;

use crate::state::AppState;
use crate::utils::truncate;

pub struct TransactionsView {
    table_state: TableState,
    scroll_state: ScrollbarState,
}

impl TransactionsView {
    pub fn new(count: usize) -> Self {
        let mut table_state = TableState::default();
        if count > 0 {
            table_state.select(Some(0));
        }
        Self {
            table_state,
            scroll_state: ScrollbarState::new(count),
        }
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.table_state.selected()
    }

    pub fn update_count(&mut self, count: usize) {
        self.scroll_state = ScrollbarState::new(count);
        if count == 0 {
            self.table_state.select(None);
        } else if self.table_state.selected().map_or(true, |i| i >= count) {
            self.table_state.select(Some(0));
            self.scroll_state = self.scroll_state.position(0);
        }
    }

    pub fn navigate_down(&mut self, max: usize) {
        if max == 0 {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => (i + 1).min(max - 1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    pub fn navigate_up(&mut self) {
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    pub fn page_down(&mut self, max: usize, page_size: usize) {
        if max == 0 {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => (i + page_size).min(max - 1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    pub fn page_up(&mut self, page_size: usize) {
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(page_size),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    pub fn home(&mut self) {
        self.table_state.select(Some(0));
        self.scroll_state = self.scroll_state.position(0);
    }

    pub fn end(&mut self, max: usize) {
        if max > 0 {
            let last = max - 1;
            self.table_state.select(Some(last));
            self.scroll_state = self.scroll_state.position(last);
        }
    }
}

impl super::Component for TransactionsView {
    fn render(&self, frame: &mut Frame, area: Rect, state: &AppState, focused: bool) {
        let border_style = if focused {
            Style::new()
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let header = Row::new(vec![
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

        let rows: Vec<Row> = state.visible_transactions().map(|t| {
            let date = t.date.split('T').next().unwrap_or(&t.date);
            let amount_style = if t.amount < Decimal::ZERO {
                Style::new().fg(Color::Red)
            } else {
                Style::new().fg(Color::Green)
            };

            let status_cell = if t.reconciled {
                Cell::from("🔒").style(Style::new().fg(Color::DarkGray))
            } else if t.cleared {
                Cell::from("✓").style(Style::new().fg(Color::Green))
            } else {
                Cell::from(" ")
            };

            Row::new(vec![
                status_cell,
                Cell::from(date.to_string()),
                Cell::from(truncate(&t.description, 40)),
                Cell::from(truncate(t.display_category(), 20)),
                Cell::from(format!("{:>10.2} {}", t.amount, t.currency)).style(amount_style),
                Cell::from(format!("{:>12.2}", t.balance)),
                Cell::from(truncate(&t.account_name, 20)),
            ])
        }).collect();

        let widths = [
            Constraint::Length(2),
            Constraint::Length(12),
            Constraint::Min(20),
            Constraint::Length(22),
            Constraint::Length(18),
            Constraint::Length(14),
            Constraint::Length(22),
        ];

        let title = format!(" Transactions ({}) ", state.filtered_indices.len());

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

        frame.render_stateful_widget(table, area, &mut self.table_state.clone());

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: area.right().saturating_sub(1),
            y: area.y + 1,
            width: 1,
            height: area.height.saturating_sub(2),
        };

        frame.render_stateful_widget(scrollbar, scrollbar_area, &mut self.scroll_state.clone());
    }
}
