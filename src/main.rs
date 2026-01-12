use std::{fs::File, io::BufReader, path::PathBuf};

use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use directories::ProjectDirs;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Text},
    widgets::{Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, TableState},
    DefaultTerminal, Frame,
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Deserializer};

fn deserialize_nullable_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<f64>::deserialize(deserializer).map(|opt| opt.unwrap_or(0.0))
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct JsonTransaction {
    id: Option<String>,
    account_name: Option<String>,
    date: String,
    description: Option<String>,
    category_name: Option<String>,
    #[serde(deserialize_with = "deserialize_nullable_f64")]
    amount: f64,
    #[serde(deserialize_with = "deserialize_nullable_f64")]
    balance: f64,
    currency: Option<String>,
}

struct Transaction {
    id: String,
    account_name: String,
    date: String,
    description: String,
    category_name: String,
    user_category: Option<String>,
    amount: f64,
    balance: f64,
    currency: String,
}

impl Transaction {
    fn display_category(&self) -> &str {
        self.user_category.as_deref().unwrap_or(&self.category_name)
    }
}

impl JsonTransaction {
    fn to_transaction(self) -> Transaction {
        let id = self.id.unwrap_or_else(|| {
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            self.date.hash(&mut hasher);
            self.amount.to_bits().hash(&mut hasher);
            self.description.as_deref().unwrap_or("").hash(&mut hasher);
            self.account_name.as_deref().unwrap_or("").hash(&mut hasher);
            format!("gen_{:016x}", hasher.finish())
        });

        Transaction {
            id,
            account_name: self.account_name.unwrap_or_default(),
            date: self.date,
            description: self.description.unwrap_or_default(),
            category_name: self.category_name.unwrap_or_default(),
            user_category: None,
            amount: self.amount,
            balance: self.balance,
            currency: self.currency.unwrap_or_else(|| "DKK".into()),
        }
    }
}

fn get_db_path() -> Result<PathBuf> {
    let proj_dirs = ProjectDirs::from("", "", "shellout")
        .ok_or_else(|| color_eyre::eyre::eyre!("Could not determine data directory"))?;
    let data_dir = proj_dirs.data_dir();
    std::fs::create_dir_all(data_dir)?;
    Ok(data_dir.join("transactions.db"))
}

fn init_db(conn: &Connection) -> Result<()> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS transactions (
            id TEXT PRIMARY KEY,
            account_name TEXT NOT NULL,
            date TEXT NOT NULL,
            description TEXT NOT NULL,
            category_name TEXT NOT NULL,
            user_category TEXT,
            amount REAL NOT NULL,
            balance REAL NOT NULL,
            currency TEXT NOT NULL
        )",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_transactions_date ON transactions(date DESC)",
        [],
    )?;
    conn.execute(
        "ALTER TABLE transactions ADD COLUMN user_category TEXT",
        [],
    ).ok();
    Ok(())
}

fn import_transactions(conn: &Connection, path: &PathBuf) -> Result<(usize, usize)> {
    let file = File::open(path)?;
    let reader = BufReader::with_capacity(1024 * 1024, file);
    let json_transactions: Vec<JsonTransaction> = serde_json::from_reader(reader)?;

    let mut imported = 0;
    let mut skipped = 0;

    for jt in json_transactions {
        let t = jt.to_transaction();
        let result = conn.execute(
            "INSERT OR IGNORE INTO transactions (id, account_name, date, description, category_name, amount, balance, currency)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![t.id, t.account_name, t.date, t.description, t.category_name, t.amount, t.balance, t.currency],
        )?;
        if result > 0 {
            imported += 1;
        } else {
            skipped += 1;
        }
    }

    Ok((imported, skipped))
}

fn load_transactions(conn: &Connection) -> Result<Vec<Transaction>> {
    let mut stmt = conn.prepare(
        "SELECT id, account_name, date, description, category_name, user_category, amount, balance, currency
         FROM transactions ORDER BY date DESC, id DESC"
    )?;

    let transactions = stmt.query_map([], |row| {
        Ok(Transaction {
            id: row.get(0)?,
            account_name: row.get(1)?,
            date: row.get(2)?,
            description: row.get(3)?,
            category_name: row.get(4)?,
            user_category: row.get(5)?,
            amount: row.get(6)?,
            balance: row.get(7)?,
            currency: row.get(8)?,
        })
    })?
    .collect::<Result<Vec<_>, _>>()?;

    Ok(transactions)
}

fn load_categories(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT category FROM (
            SELECT category_name AS category FROM transactions WHERE category_name != ''
            UNION
            SELECT user_category AS category FROM transactions WHERE user_category IS NOT NULL AND user_category != ''
        ) ORDER BY category"
    )?;
    let categories = stmt.query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(categories)
}

fn update_user_category(conn: &Connection, transaction_id: &str, category: &str) -> Result<()> {
    conn.execute(
        "UPDATE transactions SET user_category = ?1 WHERE id = ?2",
        params![category, transaction_id],
    )?;
    Ok(())
}

fn fuzzy_match(query: &str, target: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let query_lower = query.to_lowercase();
    let target_lower = target.to_lowercase();

    let mut query_chars = query_lower.chars().peekable();
    for c in target_lower.chars() {
        if query_chars.peek() == Some(&c) {
            query_chars.next();
        }
    }
    query_chars.peek().is_none()
}

fn fuzzy_score(query: &str, target: &str) -> i32 {
    if query.is_empty() {
        return 0;
    }
    let query_lower = query.to_lowercase();
    let target_lower = target.to_lowercase();

    if target_lower.starts_with(&query_lower) {
        return 1000 - target.len() as i32;
    }
    if target_lower.contains(&query_lower) {
        return 500 - target.len() as i32;
    }

    let mut score = 0;
    let mut query_chars = query_lower.chars().peekable();
    let mut prev_matched = false;

    for c in target_lower.chars() {
        if query_chars.peek() == Some(&c) {
            query_chars.next();
            score += if prev_matched { 20 } else { 10 };
            prev_matched = true;
        } else {
            prev_matched = false;
        }
    }

    score - target.len() as i32
}

#[derive(Default)]
struct CategoryPicker {
    input: String,
    all_categories: Vec<String>,
    filtered: Vec<String>,
    list_state: ListState,
}

impl CategoryPicker {
    fn new(categories: Vec<String>) -> Self {
        let filtered = categories.clone();
        let mut picker = Self {
            input: String::new(),
            all_categories: categories,
            filtered,
            list_state: ListState::default(),
        };
        if !picker.filtered.is_empty() {
            picker.list_state.select(Some(0));
        }
        picker
    }

    fn update_filter(&mut self) {
        let mut matches: Vec<_> = self.all_categories
            .iter()
            .filter(|cat| fuzzy_match(&self.input, cat))
            .map(|cat| (cat.clone(), fuzzy_score(&self.input, cat)))
            .collect();

        matches.sort_by(|a, b| b.1.cmp(&a.1));
        self.filtered = matches.into_iter().map(|(cat, _)| cat).collect();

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
            Some(i) => (i + 1).min(self.filtered.len() - 1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn previous(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn selected(&self) -> Option<&str> {
        self.list_state.selected()
            .and_then(|i| self.filtered.get(i))
            .map(|s| s.as_str())
    }

    fn input_or_selected(&self) -> &str {
        if !self.input.is_empty() && (self.filtered.is_empty() || self.list_state.selected().is_none()) {
            &self.input
        } else {
            self.selected().unwrap_or(&self.input)
        }
    }
}

enum Mode {
    Normal,
    CategoryEdit(CategoryPicker),
}

struct App {
    transactions: Vec<Transaction>,
    state: TableState,
    scroll_state: ScrollbarState,
    mode: Mode,
    db_path: PathBuf,
}

impl App {
    fn new(transactions: Vec<Transaction>, db_path: PathBuf) -> Self {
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

    fn run(mut self, mut terminal: DefaultTerminal) -> Result<()> {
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

fn print_usage() {
    eprintln!("Usage: shellout <command>");
    eprintln!();
    eprintln!("Commands:");
    eprintln!("  import <file>  Import transactions from JSON file");
    eprintln!("  view           View transactions in TUI (default)");
}

fn main() -> Result<()> {
    color_eyre::install()?;

    let args: Vec<String> = std::env::args().collect();
    let command = args.get(1).map(|s| s.as_str());

    let db_path = get_db_path()?;
    let conn = Connection::open(&db_path)?;
    init_db(&conn)?;

    match command {
        Some("import") => {
            let file = args.get(2).ok_or_else(|| {
                color_eyre::eyre::eyre!("Usage: shellout import <file>")
            })?;
            let path = PathBuf::from(file);
            let (imported, skipped) = import_transactions(&conn, &path)?;
            println!("Imported {} transactions ({} duplicates skipped)", imported, skipped);
            println!("Database: {}", db_path.display());
        }
        Some("view") | None => {
            let transactions = load_transactions(&conn)?;
            drop(conn);
            if transactions.is_empty() {
                eprintln!("No transactions found. Import some first:");
                eprintln!("  shellout import <file.json>");
                return Ok(());
            }
            let app = App::new(transactions, db_path);
            let terminal = ratatui::init();
            let result = app.run(terminal);
            ratatui::restore();
            result?;
        }
        Some(cmd) => {
            eprintln!("Unknown command: {}", cmd);
            print_usage();
            std::process::exit(1);
        }
    }

    Ok(())
}
