use std::{fs::File, io::BufReader, path::PathBuf};

use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use directories::ProjectDirs;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::Text,
    widgets::{Block, Borders, Cell, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, TableState},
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
    amount: f64,
    balance: f64,
    currency: String,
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
        "SELECT id, account_name, date, description, category_name, amount, balance, currency
         FROM transactions ORDER BY date DESC, id DESC"
    )?;

    let transactions = stmt.query_map([], |row| {
        Ok(Transaction {
            id: row.get(0)?,
            account_name: row.get(1)?,
            date: row.get(2)?,
            description: row.get(3)?,
            category_name: row.get(4)?,
            amount: row.get(5)?,
            balance: row.get(6)?,
            currency: row.get(7)?,
        })
    })?
    .collect::<Result<Vec<_>, _>>()?;

    Ok(transactions)
}

struct App {
    transactions: Vec<Transaction>,
    state: TableState,
    scroll_state: ScrollbarState,
}

impl App {
    fn new(transactions: Vec<Transaction>) -> Self {
        let len = transactions.len();
        let mut state = TableState::default();
        if !transactions.is_empty() {
            state.select(Some(0));
        }
        Self {
            transactions,
            state,
            scroll_state: ScrollbarState::new(len),
        }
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

    fn run(mut self, mut terminal: DefaultTerminal) -> Result<()> {
        loop {
            terminal.draw(|frame| self.draw(frame))?;

            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                let page_size = terminal.size()?.height.saturating_sub(6) as usize;
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Char('j') | KeyCode::Down => self.next(),
                    KeyCode::Char('k') | KeyCode::Up => self.previous(),
                    KeyCode::Char('d') | KeyCode::PageDown => self.page_down(page_size / 2),
                    KeyCode::Char('u') | KeyCode::PageUp => self.page_up(page_size / 2),
                    KeyCode::Char('g') | KeyCode::Home => self.home(),
                    KeyCode::Char('G') | KeyCode::End => self.end(),
                    _ => {}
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
                Cell::from(truncate(&t.category_name, 20)),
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

    fn render_footer(&self, frame: &mut Frame, area: Rect) {
        let selected = self.state.selected().map(|i| i + 1).unwrap_or(0);
        let total = self.transactions.len();
        let footer = Text::raw(format!(
            " {}/{} | j/k: navigate | d/u: page | g/G: home/end | q: quit",
            selected, total
        ))
        .style(Style::new().fg(Color::DarkGray));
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
            if transactions.is_empty() {
                eprintln!("No transactions found. Import some first:");
                eprintln!("  shellout import <file.json>");
                return Ok(());
            }
            let app = App::new(transactions);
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
