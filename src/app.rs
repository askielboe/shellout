use std::path::PathBuf;

use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Text},
    widgets::{Block, Borders, Cell, Clear, List, ListItem, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, TableState},
    DefaultTerminal, Frame,
};
use rusqlite::Connection;

use crate::db::{load_categories, update_user_category};
use crate::models::Transaction;
use crate::picker::CategoryPicker;

pub enum Mode {
    Normal,
    CategoryEdit(CategoryPicker),
}

pub struct App {
    transactions: Vec<Transaction>,
    state: TableState,
    scroll_state: ScrollbarState,
    mode: Mode,
    db_path: PathBuf,
}

impl App {
    pub fn new(transactions: Vec<Transaction>, db_path: PathBuf) -> Self {
        let len = transactions.len();
        let mut state = TableState::default();
        if !transactions.is_empty() {
            state.select(Some(0));
        }
        Self {
            transactions,
            state,
            scroll_state: ScrollbarState::new(len),
            mode: Mode::Normal,
            db_path,
        }
    }

    fn selected_transaction(&self) -> Option<&Transaction> {
        self.state.selected().and_then(|i| self.transactions.get(i))
    }

    fn selected_transaction_mut(&mut self) -> Option<&mut Transaction> {
        self.state.selected().and_then(|i| self.transactions.get_mut(i))
    }

    fn next(&mut self) {
        if self.transactions.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => (i + 1).min(self.transactions.len() - 1),
            None => 0,
        };
        self.state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn previous(&mut self) {
        if self.transactions.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn page_down(&mut self, page_size: usize) {
        if self.transactions.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => (i + page_size).min(self.transactions.len() - 1),
            None => 0,
        };
        self.state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn page_up(&mut self, page_size: usize) {
        if self.transactions.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => i.saturating_sub(page_size),
            None => 0,
        };
        self.state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn home(&mut self) {
        if !self.transactions.is_empty() {
            self.state.select(Some(0));
            self.scroll_state = self.scroll_state.position(0);
        }
    }

    fn end(&mut self) {
        if !self.transactions.is_empty() {
            let last = self.transactions.len() - 1;
            self.state.select(Some(last));
            self.scroll_state = self.scroll_state.position(last);
        }
    }

    fn open_category_picker(&mut self) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        let categories = load_categories(&conn)?;
        self.mode = Mode::CategoryEdit(CategoryPicker::new(categories));
        Ok(())
    }

    fn apply_category(&mut self) -> Result<()> {
        if let Mode::CategoryEdit(ref picker) = self.mode {
            let new_category = picker.input_or_selected().to_string();
            if let Some(transaction) = self.selected_transaction() {
                let conn = Connection::open(&self.db_path)?;
                update_user_category(&conn, &transaction.id, &new_category)?;
            }
            if let Some(transaction) = self.selected_transaction_mut() {
                transaction.user_category = Some(new_category);
            }
        }
        self.mode = Mode::Normal;
        Ok(())
    }

    pub fn run(mut self, mut terminal: DefaultTerminal) -> Result<()> {
        loop {
            terminal.draw(|frame| self.draw(frame))?;

            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                match &mut self.mode {
                    Mode::Normal => {
                        let page_size = terminal.size()?.height.saturating_sub(6) as usize;
                        match key.code {
                            KeyCode::Char('q') | KeyCode::Esc => break,
                            KeyCode::Char('j') | KeyCode::Down => self.next(),
                            KeyCode::Char('k') | KeyCode::Up => self.previous(),
                            KeyCode::Char('d') | KeyCode::PageDown => self.page_down(page_size / 2),
                            KeyCode::Char('u') | KeyCode::PageUp => self.page_up(page_size / 2),
                            KeyCode::Char('g') | KeyCode::Home => self.home(),
                            KeyCode::Char('G') | KeyCode::End => self.end(),
                            KeyCode::Char('c') => self.open_category_picker()?,
                            _ => {}
                        }
                    }
                    Mode::CategoryEdit(picker) => {
                        match key.code {
                            KeyCode::Esc => self.mode = Mode::Normal,
                            KeyCode::Enter => self.apply_category()?,
                            KeyCode::Down | KeyCode::Tab => picker.next(),
                            KeyCode::Up | KeyCode::BackTab => picker.previous(),
                            KeyCode::Backspace => {
                                picker.input.pop();
                                picker.update_filter();
                            }
                            KeyCode::Char(c) => {
                                picker.input.push(c);
                                picker.update_filter();
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let layout = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).split(area);

        self.render_table(frame, layout[0]);
        self.render_footer(frame, layout[1]);

        if matches!(self.mode, Mode::CategoryEdit(_)) {
            self.render_category_popup(frame, area);
        }
    }

    fn render_table(&mut self, frame: &mut Frame, area: Rect) {
        let header = Row::new(vec![
            Cell::from("Date"),
            Cell::from("Description"),
            Cell::from("Category"),
            Cell::from("Amount"),
            Cell::from("Balance"),
            Cell::from("Account"),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let rows = self.transactions.iter().map(|t| {
            let date = t.date.split('T').next().unwrap_or(&t.date);
            let amount_style = if t.amount < 0.0 {
                Style::new().fg(Color::Red)
            } else {
                Style::new().fg(Color::Green)
            };

            Row::new(vec![
                Cell::from(date.to_string()),
                Cell::from(truncate(&t.description, 40)),
                Cell::from(truncate(t.display_category(), 20)),
                Cell::from(format!("{:>10.2} {}", t.amount, t.currency)).style(amount_style),
                Cell::from(format!("{:>12.2}", t.balance)),
                Cell::from(truncate(&t.account_name, 20)),
            ])
        });

        let widths = [
            Constraint::Length(12),
            Constraint::Min(20),
            Constraint::Length(22),
            Constraint::Length(18),
            Constraint::Length(14),
            Constraint::Length(22),
        ];

        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(format!(" Transactions ({}) ", self.transactions.len()))
                    .title_style(Style::new().bold()),
            );

        frame.render_stateful_widget(table, area, &mut self.state);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: area.right().saturating_sub(1),
            y: area.y + 1,
            width: 1,
            height: area.height.saturating_sub(2),
        };

        frame.render_stateful_widget(scrollbar, scrollbar_area, &mut self.scroll_state);
    }

    fn render_category_popup(&mut self, frame: &mut Frame, area: Rect) {
        let Mode::CategoryEdit(picker) = &mut self.mode else { return };

        let popup_width = 50.min(area.width.saturating_sub(4));
        let popup_height = 15.min(area.height.saturating_sub(4));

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
            .title(" Set Category ")
            .title_style(Style::new().bold().fg(Color::Cyan));

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let layout = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(1),
        ]).split(inner);

        let input_block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Yellow))
            .title(" Search ");

        let input_text = Paragraph::new(picker.input.as_str())
            .block(input_block);
        frame.render_widget(input_text, layout[0]);

        let items: Vec<ListItem> = picker.filtered
            .iter()
            .take(popup_height.saturating_sub(5) as usize)
            .map(|cat| ListItem::new(Line::from(cat.as_str())))
            .collect();

        let list = List::new(items)
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, layout[1], &mut picker.list_state);
    }

    fn render_footer(&self, frame: &mut Frame, area: Rect) {
        let footer_text = match &self.mode {
            Mode::Normal => {
                let selected = self.state.selected().map(|i| i + 1).unwrap_or(0);
                let total = self.transactions.len();
                format!(
                    " {}/{} | j/k: navigate | d/u: page | g/G: home/end | c: category | q: quit",
                    selected, total
                )
            }
            Mode::CategoryEdit(_) => {
                " Type to search | ↑/↓: select | Enter: apply | Esc: cancel".to_string()
            }
        };

        let footer = Text::raw(footer_text).style(Style::new().fg(Color::DarkGray));
        frame.render_widget(footer, area);
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    }
}
