use std::{fs::File, io::BufReader, path::PathBuf};

use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::Text,
    widgets::{Block, Borders, Cell, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, TableState},
    DefaultTerminal, Frame,
};
use serde::{Deserialize, Deserializer};

fn deserialize_nullable_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<f64>::deserialize(deserializer).map(|opt| opt.unwrap_or(0.0))
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Transaction {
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

    fn load(path: PathBuf) -> Result<Self> {
        let file = File::open(path)?;
        let reader = BufReader::with_capacity(1024 * 1024, file);
        let mut transactions: Vec<Transaction> = serde_json::from_reader(reader)?;
        transactions.reverse();
        Ok(Self::new(transactions))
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
            let desc = t.description.as_deref().unwrap_or("-");
            let cat = t.category_name.as_deref().unwrap_or("-");
            let curr = t.currency.as_deref().unwrap_or("DKK");
            let acct = t.account_name.as_deref().unwrap_or("-");

            let amount_style = if t.amount < 0.0 {
                Style::new().fg(Color::Red)
            } else {
                Style::new().fg(Color::Green)
            };

            Row::new(vec![
                Cell::from(date.to_string()),
                Cell::from(truncate(desc, 40)),
                Cell::from(truncate(cat, 20)),
                Cell::from(format!("{:>10.2} {}", t.amount, curr)).style(amount_style),
                Cell::from(format!("{:>12.2}", t.balance)),
                Cell::from(truncate(acct, 20)),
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

fn main() -> Result<()> {
    color_eyre::install()?;

    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "alle-poster-2025-11-19.json".into());

    let app = App::load(PathBuf::from(path))?;

    let terminal = ratatui::init();
    let result = app.run(terminal);
    ratatui::restore();

    result
}
