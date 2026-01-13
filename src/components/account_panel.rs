use color_eyre::Result;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style, Stylize},
    text::Line,
    widgets::{Block, Borders, List, ListItem, ListState},
    Frame,
};

use crate::action::Action;
use crate::models::Account;
use crate::state::AppState;
use crate::utils::truncate;

#[derive(Clone)]
pub enum AccountRow {
    AllAccounts,
    Budget,
    Schedule,
    Separator,
    Active(usize),
    ArchivedHeader,
    Archived(usize),
}

pub struct AccountPanel {
    pub active_accounts: Vec<Account>,
    pub archived_accounts: Vec<Account>,
    pub rows: Vec<AccountRow>,
    pub list_state: ListState,
}

impl AccountPanel {
    pub fn new(accounts: Vec<Account>, archived_names: Vec<String>, order: Vec<String>) -> Self {
        let archived_set: std::collections::HashSet<_> = archived_names.iter().collect();
        let mut active_accounts = Vec::new();
        let mut archived_accounts = Vec::new();

        for account in accounts {
            if archived_set.contains(&account.name) {
                archived_accounts.push(account);
            } else {
                active_accounts.push(account);
            }
        }

        if !order.is_empty() {
            let order_map: std::collections::HashMap<_, _> = order.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
            active_accounts.sort_by_key(|a| order_map.get(a.name.as_str()).copied().unwrap_or(usize::MAX));
            archived_accounts.sort_by_key(|a| order_map.get(a.name.as_str()).copied().unwrap_or(usize::MAX));
        }

        let mut panel = Self {
            active_accounts,
            archived_accounts,
            rows: Vec::new(),
            list_state: ListState::default(),
        };
        panel.rebuild_rows();
        panel.list_state.select(Some(0));
        panel
    }

    fn rebuild_rows(&mut self) {
        self.rows.clear();
        self.rows.push(AccountRow::AllAccounts);
        self.rows.push(AccountRow::Budget);
        self.rows.push(AccountRow::Schedule);
        self.rows.push(AccountRow::Separator);
        for i in 0..self.active_accounts.len() {
            self.rows.push(AccountRow::Active(i));
        }
        if !self.archived_accounts.is_empty() {
            self.rows.push(AccountRow::Separator);
            self.rows.push(AccountRow::ArchivedHeader);
            for i in 0..self.archived_accounts.len() {
                self.rows.push(AccountRow::Archived(i));
            }
        }
    }

    pub fn selected_row(&self) -> Option<&AccountRow> {
        self.list_state.selected().and_then(|i| self.rows.get(i))
    }

    fn is_selectable(&self, idx: usize) -> bool {
        matches!(
            self.rows.get(idx),
            Some(AccountRow::AllAccounts | AccountRow::Budget | AccountRow::Schedule | AccountRow::Active(_) | AccountRow::Archived(_))
        )
    }

    pub fn next(&mut self) {
        let current = self.list_state.selected().unwrap_or(0);
        for i in (current + 1)..self.rows.len() {
            if self.is_selectable(i) {
                self.list_state.select(Some(i));
                return;
            }
        }
    }

    pub fn previous(&mut self) {
        let current = self.list_state.selected().unwrap_or(0);
        for i in (0..current).rev() {
            if self.is_selectable(i) {
                self.list_state.select(Some(i));
                return;
            }
        }
    }

    pub fn selected_account(&self) -> Option<&str> {
        match self.selected_row() {
            Some(AccountRow::AllAccounts) => None,
            Some(AccountRow::Active(i)) => Some(&self.active_accounts[*i].name),
            Some(AccountRow::Archived(i)) => Some(&self.archived_accounts[*i].name),
            _ => None,
        }
    }

    pub fn is_budget_selected(&self) -> bool {
        matches!(self.selected_row(), Some(AccountRow::Budget))
    }

    pub fn is_schedule_selected(&self) -> bool {
        matches!(self.selected_row(), Some(AccountRow::Schedule))
    }

    pub fn archive_selected(&mut self) {
        if let Some(AccountRow::Active(i)) = self.selected_row().cloned() {
            let account = self.active_accounts.remove(i);
            self.archived_accounts.push(account);
            self.archived_accounts.sort_by(|a, b| a.name.cmp(&b.name));
            self.rebuild_rows();
            self.list_state.select(Some(0));
        }
    }

    pub fn unarchive_selected(&mut self) {
        if let Some(AccountRow::Archived(i)) = self.selected_row().cloned() {
            let account = self.archived_accounts.remove(i);
            self.active_accounts.push(account);
            self.active_accounts.sort_by(|a, b| a.name.cmp(&b.name));
            self.rebuild_rows();
            self.list_state.select(Some(0));
        }
    }

    pub fn move_down(&mut self) -> bool {
        match self.selected_row().cloned() {
            Some(AccountRow::Active(i)) if i + 1 < self.active_accounts.len() => {
                self.active_accounts.swap(i, i + 1);
                self.rebuild_rows();
                self.next();
                true
            }
            Some(AccountRow::Archived(i)) if i + 1 < self.archived_accounts.len() => {
                self.archived_accounts.swap(i, i + 1);
                self.rebuild_rows();
                self.next();
                true
            }
            _ => false,
        }
    }

    pub fn move_up(&mut self) -> bool {
        match self.selected_row().cloned() {
            Some(AccountRow::Active(i)) if i > 0 => {
                self.active_accounts.swap(i, i - 1);
                self.rebuild_rows();
                self.previous();
                true
            }
            Some(AccountRow::Archived(i)) if i > 0 => {
                self.archived_accounts.swap(i, i - 1);
                self.rebuild_rows();
                self.previous();
                true
            }
            _ => false,
        }
    }

    pub fn get_order(&self) -> Vec<String> {
        self.active_accounts.iter()
            .chain(self.archived_accounts.iter())
            .map(|a| a.name.clone())
            .collect()
    }
}

impl super::Component for AccountPanel {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> Action {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                self.next();
                Action::Noop
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.previous();
                Action::Noop
            }
            KeyCode::Char('J') => {
                if self.move_down() {
                    Action::MoveDown
                } else {
                    Action::Noop
                }
            }
            KeyCode::Char('K') => {
                if self.move_up() {
                    Action::MoveUp
                } else {
                    Action::Noop
                }
            }
            KeyCode::Enter => Action::SelectItem,
            KeyCode::Char('a') => Action::ToggleArchive,
            _ => Action::Noop,
        }
    }

    fn update(&mut self, action: &Action, _state: &mut AppState) -> Result<Option<Action>> {
        match action {
            Action::NavigateDown => {
                self.next();
            }
            Action::NavigateUp => {
                self.previous();
            }
            _ => {}
        }
        Ok(None)
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState, focused: bool) {
        let border_style = if focused {
            Style::new().fg(Color::Cyan)
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(" Accounts ")
            .title_style(Style::new().bold());

        let inner_width = area.width.saturating_sub(4) as usize;
        let separator_line: String = "─".repeat(inner_width);

        let items: Vec<ListItem> = self.rows.iter().map(|row| {
            match row {
                AccountRow::AllAccounts => {
                    ListItem::new(Line::from("  All Accounts"))
                }
                AccountRow::Budget => {
                    ListItem::new(Line::from("  Budget"))
                }
                AccountRow::Schedule => {
                    ListItem::new(Line::from("  Schedule"))
                }
                AccountRow::Separator => {
                    ListItem::new(Line::from(format!("  {}", separator_line)))
                        .style(Style::new().fg(Color::DarkGray))
                }
                AccountRow::Active(i) => {
                    let account = &self.active_accounts[*i];
                    let balance_str = format!("{:>10.2} {}", account.balance, account.currency);
                    let name_width = inner_width.saturating_sub(balance_str.len()).saturating_sub(3);
                    let line = format!("  {:<width$} {}",
                        truncate(&account.name, name_width),
                        balance_str,
                        width = name_width
                    );
                    ListItem::new(Line::from(line))
                }
                AccountRow::ArchivedHeader => {
                    ListItem::new(Line::from("  Archived"))
                        .style(Style::new().fg(Color::DarkGray).add_modifier(Modifier::ITALIC))
                }
                AccountRow::Archived(i) => {
                    let account = &self.archived_accounts[*i];
                    let balance_str = format!("{:>10.2} {}", account.balance, account.currency);
                    let name_width = inner_width.saturating_sub(balance_str.len()).saturating_sub(3);
                    let line = format!("  {:<width$} {}",
                        truncate(&account.name, name_width),
                        balance_str,
                        width = name_width
                    );
                    ListItem::new(Line::from(line)).style(Style::new().fg(Color::DarkGray))
                }
            }
        }).collect();

        let list = List::new(items)
            .block(block)
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, area, &mut self.list_state.clone());
    }

    fn help_text(&self) -> &'static str {
        "j/k: navigate | a: archive | Enter: select"
    }
}
