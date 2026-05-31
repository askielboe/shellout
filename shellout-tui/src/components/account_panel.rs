use std::collections::HashSet;

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, List, ListItem, ListState},
};

use crate::models::Account;
use crate::state::AppState;
use crate::utils::{pad_to_width, truncate};

#[derive(Clone)]
pub enum AccountRow {
    Transactions,
    Budget,
    Schedule,
    Settings,
    Separator,
    Active(usize),
    ArchivedHeader,
    Archived(usize),
}

#[derive(Clone, Copy)]
pub enum ViewSelection {
    Transactions,
    Budget,
    Schedule,
    Settings,
}

pub struct AccountPanel {
    pub active_accounts: Vec<Account>,
    pub archived_accounts: Vec<Account>,
    pub rows: Vec<AccountRow>,
    pub list_state: ListState,
    pub archived_folded: bool,
    pub cleared_accounts: HashSet<String>,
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
            let order_map: std::collections::HashMap<_, _> = order
                .iter()
                .enumerate()
                .map(|(i, n)| (n.as_str(), i))
                .collect();
            active_accounts.sort_by_key(|a| {
                order_map
                    .get(a.name.as_str())
                    .copied()
                    .unwrap_or(usize::MAX)
            });
            archived_accounts.sort_by_key(|a| {
                order_map
                    .get(a.name.as_str())
                    .copied()
                    .unwrap_or(usize::MAX)
            });
        }

        let mut panel = Self {
            active_accounts,
            archived_accounts,
            rows: Vec::new(),
            list_state: ListState::default(),
            archived_folded: true,
            cleared_accounts: HashSet::new(),
        };
        panel.rebuild_rows();
        panel.list_state.select(Some(0));
        panel
    }

    /// All accounts (active + archived), used as net-worth balance anchors.
    pub fn all_accounts(&self) -> Vec<Account> {
        self.active_accounts
            .iter()
            .chain(self.archived_accounts.iter())
            .cloned()
            .collect()
    }

    /// Refreshes balances/currencies for known accounts from a fresh list,
    /// matching by name. Preserves ordering, the archived split, and selection.
    pub fn update_balances(&mut self, accounts: &[Account]) {
        let by_name: std::collections::HashMap<&str, &Account> =
            accounts.iter().map(|a| (a.name.as_str(), a)).collect();
        for acc in self
            .active_accounts
            .iter_mut()
            .chain(self.archived_accounts.iter_mut())
        {
            if let Some(fresh) = by_name.get(acc.name.as_str()) {
                acc.balance = fresh.balance;
                acc.currency = fresh.currency.clone();
            }
        }
    }

    fn rebuild_rows(&mut self) {
        self.rows.clear();
        self.rows.push(AccountRow::Budget);
        self.rows.push(AccountRow::Transactions);
        self.rows.push(AccountRow::Schedule);
        self.rows.push(AccountRow::Settings);
        self.rows.push(AccountRow::Separator);
        for i in 0..self.active_accounts.len() {
            self.rows.push(AccountRow::Active(i));
        }
        if !self.archived_accounts.is_empty() {
            self.rows.push(AccountRow::Separator);
            self.rows.push(AccountRow::ArchivedHeader);
            if !self.archived_folded {
                for i in 0..self.archived_accounts.len() {
                    self.rows.push(AccountRow::Archived(i));
                }
            }
        }
    }

    pub fn selected_row(&self) -> Option<&AccountRow> {
        self.list_state.selected().and_then(|i| self.rows.get(i))
    }

    fn is_selectable(&self, idx: usize) -> bool {
        matches!(
            self.rows.get(idx),
            Some(
                AccountRow::Budget
                    | AccountRow::Transactions
                    | AccountRow::Schedule
                    | AccountRow::Settings
                    | AccountRow::Active(_)
                    | AccountRow::ArchivedHeader
                    | AccountRow::Archived(_)
            )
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
            Some(AccountRow::Transactions) => None,
            Some(AccountRow::Active(i)) => Some(&self.active_accounts[*i].name),
            Some(AccountRow::Archived(i)) => Some(&self.archived_accounts[*i].name),
            _ => None,
        }
    }

    pub fn select_account_by_name(&mut self, name: &str) -> bool {
        for (i, row) in self.rows.iter().enumerate() {
            match row {
                AccountRow::Active(idx) if self.active_accounts[*idx].name == name => {
                    self.list_state.select(Some(i));
                    return true;
                }
                AccountRow::Archived(idx) if self.archived_accounts[*idx].name == name => {
                    self.list_state.select(Some(i));
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    pub fn is_budget_selected(&self) -> bool {
        matches!(self.selected_row(), Some(AccountRow::Budget))
    }

    pub fn is_schedule_selected(&self) -> bool {
        matches!(self.selected_row(), Some(AccountRow::Schedule))
    }

    pub fn is_settings_selected(&self) -> bool {
        matches!(self.selected_row(), Some(AccountRow::Settings))
    }

    pub fn is_archived_header_selected(&self) -> bool {
        matches!(self.selected_row(), Some(AccountRow::ArchivedHeader))
    }

    pub fn toggle_archived_fold(&mut self) {
        self.archived_folded = !self.archived_folded;
        self.rebuild_rows();
    }

    pub fn select_view(&mut self, view: ViewSelection) {
        let target_row = match view {
            ViewSelection::Transactions => AccountRow::Transactions,
            ViewSelection::Budget => AccountRow::Budget,
            ViewSelection::Schedule => AccountRow::Schedule,
            ViewSelection::Settings => AccountRow::Settings,
        };
        for (i, row) in self.rows.iter().enumerate() {
            if std::mem::discriminant(row) == std::mem::discriminant(&target_row) {
                self.list_state.select(Some(i));
                return;
            }
        }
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
        self.active_accounts
            .iter()
            .chain(self.archived_accounts.iter())
            .map(|a| a.name.clone())
            .collect()
    }

    pub fn handle_mouse_scroll(&mut self, delta: i16) {
        if self.rows.is_empty() {
            return;
        }

        let offset = self.list_state.offset();
        let max_offset = self.rows.len().saturating_sub(1);
        let new_offset = if delta > 0 {
            (offset + delta as usize).min(max_offset)
        } else {
            offset.saturating_sub((-delta) as usize)
        };
        *self.list_state.offset_mut() = new_offset;

        if let Some(selected) = self.list_state.selected() {
            let viewport_height = 20;
            let visible_start = new_offset;
            let visible_end = (new_offset + viewport_height)
                .saturating_sub(1)
                .min(self.rows.len() - 1);

            if selected < visible_start {
                for i in visible_start..=visible_end {
                    if self.is_selectable(i) {
                        self.list_state.select(Some(i));
                        break;
                    }
                }
            } else if selected > visible_end {
                for i in (visible_start..=visible_end).rev() {
                    if self.is_selectable(i) {
                        self.list_state.select(Some(i));
                        break;
                    }
                }
            }
        }
    }

    pub fn handle_mouse_click(&mut self, row: u16, area: Rect) -> bool {
        let header_offset = 1;
        let content_start = area.y + header_offset;
        if row < content_start {
            return false;
        }
        let relative_row = (row - content_start) as usize;
        let scroll_offset = self.list_state.offset();
        let clicked_index = scroll_offset + relative_row;

        if clicked_index < self.rows.len() && self.is_selectable(clicked_index) {
            self.list_state.select(Some(clicked_index));
            return true;
        }
        false
    }
}

impl super::Component for AccountPanel {
    fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState, focused: bool) {
        let (border_style, border_type) = if focused {
            (Style::new().fg(Color::Cyan), BorderType::Double)
        } else {
            (Style::new().fg(Color::DarkGray), BorderType::Plain)
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(border_type)
            .border_style(border_style)
            .title(" Accounts ")
            .title_style(Style::new().bold());

        let inner_width = area.width.saturating_sub(4) as usize;
        let separator_line: String = "─".repeat(inner_width);

        let items: Vec<ListItem> = self
            .rows
            .iter()
            .map(|row| match row {
                AccountRow::Budget => ListItem::new(Line::from("  1. Budget")),
                AccountRow::Transactions => ListItem::new(Line::from("  2. Transactions")),
                AccountRow::Schedule => ListItem::new(Line::from("  3. Schedule")),
                AccountRow::Settings => ListItem::new(Line::from("  4. Settings")),
                AccountRow::Separator => ListItem::new(Line::from(format!("  {}", separator_line)))
                    .style(Style::new().fg(Color::DarkGray)),
                AccountRow::Active(i) => {
                    let account = &self.active_accounts[*i];
                    let is_cleared = self.cleared_accounts.contains(&account.name);
                    let indicator = if is_cleared { "✓" } else { " " };
                    let balance_str = format!("{:>10.2} {}", account.balance, account.currency);
                    let name_width = inner_width
                        .saturating_sub(balance_str.len())
                        .saturating_sub(4);
                    let truncated_name = truncate(&account.name, name_width);
                    let padded_name = pad_to_width(&truncated_name, name_width);
                    let line = Line::from(vec![
                        Span::styled(format!(" {}", indicator), Style::new().fg(Color::Green)),
                        Span::raw(format!(" {} {}", padded_name, balance_str)),
                    ]);
                    ListItem::new(line)
                }
                AccountRow::ArchivedHeader => {
                    let indicator = if self.archived_folded { "▶" } else { "▼" };
                    ListItem::new(Line::from(format!("  {} Archived", indicator)))
                        .style(Style::new().bold().fg(Color::Yellow))
                }
                AccountRow::Archived(i) => {
                    let account = &self.archived_accounts[*i];
                    let balance_str = format!("{:>10.2} {}", account.balance, account.currency);
                    let name_width = inner_width
                        .saturating_sub(balance_str.len())
                        .saturating_sub(3);
                    let truncated_name = truncate(&account.name, name_width);
                    let padded_name = pad_to_width(&truncated_name, name_width);
                    let line = format!("  {} {}", padded_name, balance_str);
                    ListItem::new(Line::from(line)).style(Style::new().fg(Color::DarkGray))
                }
            })
            .collect();

        let list = List::new(items)
            .block(block)
            .highlight_style(
                Style::new()
                    .add_modifier(Modifier::REVERSED)
                    .fg(Color::Cyan),
            )
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, area, &mut self.list_state);
    }
}

#[cfg(test)]
mod tests;
