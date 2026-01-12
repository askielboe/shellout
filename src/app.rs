use std::path::PathBuf;

use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Text},
    widgets::{Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, TableState},
    DefaultTerminal, Frame,
};
use rusqlite::Connection;

use crate::db::{load_categories, update_user_category};
use crate::models::{Account, Transaction};
use crate::picker::CategoryPicker;

pub enum Mode {
    Normal,
    CategoryEdit(CategoryPicker),
}

#[derive(PartialEq, Clone)]
pub enum Focus {
    Accounts,
    Transactions,
}

pub struct AccountPanel {
    pub accounts: Vec<Account>,
    pub list_state: ListState,
}

impl AccountPanel {
    pub fn new(accounts: Vec<Account>) -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        Self { accounts, list_state }
    }

    pub fn next(&mut self) {
        let len = self.accounts.len() + 1;
        let i = match self.list_state.selected() {
            Some(i) => (i + 1).min(len - 1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn previous(&mut self) {
        let i = match self.list_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn selected_account(&self) -> Option<&str> {
        match self.list_state.selected() {
            Some(0) => None,
            Some(i) => self.accounts.get(i - 1).map(|a| a.name.as_str()),
            None => None,
        }
    }
}

pub struct App {
    all_transactions: Vec<Transaction>,
    filtered_transactions: Vec<usize>,
    state: TableState,
    scroll_state: ScrollbarState,
    mode: Mode,
    db_path: PathBuf,
    panel_open: bool,
    account_panel: AccountPanel,
    focus: Focus,
}

impl App {
    pub fn new(transactions: Vec<Transaction>, accounts: Vec<Account>, db_path: PathBuf) -> Self {
        let len = transactions.len();
        let filtered: Vec<usize> = (0..len).collect();
        let mut state = TableState::default();
        if !transactions.is_empty() {
            state.select(Some(0));
        }
        Self {
            all_transactions: transactions,
            filtered_transactions: filtered,
            state,
            scroll_state: ScrollbarState::new(len),
            mode: Mode::Normal,
            db_path,
            panel_open: false,
            account_panel: AccountPanel::new(accounts),
            focus: Focus::Transactions,
        }
    }

    fn visible_transactions(&self) -> impl Iterator<Item = &Transaction> {
        self.filtered_transactions.iter().map(|&i| &self.all_transactions[i])
    }

    fn selected_transaction(&self) -> Option<&Transaction> {
        self.state.selected()
            .and_then(|i| self.filtered_transactions.get(i))
            .map(|&idx| &self.all_transactions[idx])
    }

    fn selected_transaction_mut(&mut self) -> Option<&mut Transaction> {
        self.state.selected()
            .and_then(|i| self.filtered_transactions.get(i).copied())
            .map(|idx| &mut self.all_transactions[idx])
    }

    fn update_filter(&mut self) {
        let account_filter = self.account_panel.selected_account();
        self.filtered_transactions = self.all_transactions
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                match account_filter {
                    None => true,
                    Some(name) => t.account_name == name,
                }
            })
            .map(|(i, _)| i)
            .collect();

        self.scroll_state = ScrollbarState::new(self.filtered_transactions.len());
        if self.filtered_transactions.is_empty() {
            self.state.select(None);
        } else {
            self.state.select(Some(0));
            self.scroll_state = self.scroll_state.position(0);
        }
    }

    fn next(&mut self) {
        if self.filtered_transactions.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => (i + 1).min(self.filtered_transactions.len() - 1),
            None => 0,
        };
        self.state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn previous(&mut self) {
        if self.filtered_transactions.is_empty() {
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
        if self.filtered_transactions.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => (i + page_size).min(self.filtered_transactions.len() - 1),
            None => 0,
        };
        self.state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn page_up(&mut self, page_size: usize) {
        if self.filtered_transactions.is_empty() {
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
        if !self.filtered_transactions.is_empty() {
            self.state.select(Some(0));
            self.scroll_state = self.scroll_state.position(0);
        }
    }

    fn end(&mut self) {
        if !self.filtered_transactions.is_empty() {
            let last = self.filtered_transactions.len() - 1;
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

    fn toggle_panel(&mut self) {
        self.panel_open = !self.panel_open;
        if self.panel_open {
            self.focus = Focus::Accounts;
        } else {
            self.focus = Focus::Transactions;
        }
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
                            KeyCode::Char('q') => break,
                            KeyCode::Char('e') => self.toggle_panel(),
                            KeyCode::Esc => {
                                if self.panel_open {
                                    self.panel_open = false;
                                    self.focus = Focus::Transactions;
                                } else {
                                    break;
                                }
                            }
                            KeyCode::Tab | KeyCode::BackTab if self.panel_open => {
                                self.focus = match self.focus {
                                    Focus::Accounts => Focus::Transactions,
                                    Focus::Transactions => Focus::Accounts,
                                };
                            }
                            KeyCode::Char('h') | KeyCode::Left if self.panel_open => {
                                self.focus = Focus::Accounts;
                            }
                            KeyCode::Char('l') | KeyCode::Right if self.panel_open => {
                                self.focus = Focus::Transactions;
                            }
                            KeyCode::Char('j') | KeyCode::Down => {
                                match self.focus {
                                    Focus::Accounts => self.account_panel.next(),
                                    Focus::Transactions => self.next(),
                                }
                            }
                            KeyCode::Char('k') | KeyCode::Up => {
                                match self.focus {
                                    Focus::Accounts => self.account_panel.previous(),
                                    Focus::Transactions => self.previous(),
                                }
                            }
                            KeyCode::Enter if self.focus == Focus::Accounts => {
                                self.update_filter();
                                self.focus = Focus::Transactions;
                            }
                            KeyCode::Char('d') | KeyCode::PageDown if self.focus == Focus::Transactions => {
                                self.page_down(page_size / 2);
                            }
                            KeyCode::Char('u') | KeyCode::PageUp if self.focus == Focus::Transactions => {
                                self.page_up(page_size / 2);
                            }
                            KeyCode::Char('g') | KeyCode::Home if self.focus == Focus::Transactions => {
                                self.home();
                            }
                            KeyCode::Char('G') | KeyCode::End if self.focus == Focus::Transactions => {
                                self.end();
                            }
                            KeyCode::Char('c') if self.focus == Focus::Transactions => {
                                self.open_category_picker()?;
                            }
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
        let main_layout = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).split(area);

        if self.panel_open {
            let h_layout = Layout::horizontal([Constraint::Length(30), Constraint::Min(0)])
                .split(main_layout[0]);
            self.render_account_panel(frame, h_layout[0]);
            self.render_table(frame, h_layout[1]);
        } else {
            self.render_table(frame, main_layout[0]);
        }

        self.render_footer(frame, main_layout[1]);

        if matches!(self.mode, Mode::CategoryEdit(_)) {
            self.render_category_popup(frame, area);
        }
    }

    fn render_account_panel(&mut self, frame: &mut Frame, area: Rect) {
        let border_style = if self.focus == Focus::Accounts {
            Style::new().fg(Color::Cyan)
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(" Accounts ")
            .title_style(Style::new().bold());

        let mut items: Vec<ListItem> = vec![
            ListItem::new(Line::from("  All Accounts"))
        ];

        for account in &self.account_panel.accounts {
            let line = format!("  {} {:>10.2} {}",
                truncate(&account.name, 12),
                account.balance,
                account.currency
            );
            items.push(ListItem::new(Line::from(line)));
        }

        let list = List::new(items)
            .block(block)
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, area, &mut self.account_panel.list_state);
    }

    fn render_table(&mut self, frame: &mut Frame, area: Rect) {
        let border_style = if self.focus == Focus::Transactions {
            Style::new()
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let header = Row::new(vec![
            Cell::from("Date"),
            Cell::from("Payee"),
            Cell::from("Category"),
            Cell::from("Amount"),
            Cell::from("Balance"),
            Cell::from("Account"),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let rows = self.visible_transactions().map(|t| {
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

        let title = match self.account_panel.selected_account() {
            Some(name) => format!(" {} ({}) ", name, self.filtered_transactions.len()),
            None => format!(" Transactions ({}) ", self.filtered_transactions.len()),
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
                let total = self.filtered_transactions.len();
                format!(
                    " {}/{} | e: accounts | h/l: panels | j/k: navigate | c: category | q: quit",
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
