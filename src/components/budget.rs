use std::collections::HashMap;

use color_eyre::Result;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Text},
    widgets::{Block, Borders, Cell, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, TableState},
    Frame,
};
use rust_decimal::Decimal;

use crate::action::Action;
use crate::models::Transaction;
use crate::state::AppState;
use crate::utils::truncate;

const MONTH_TAB_WIDTH: usize = 10;
const AMOUNT_COLUMN_WIDTH: u16 = 12;

pub struct CategorySum {
    pub category: String,
    pub income: Decimal,
    pub spending: Decimal,
    pub allowance: Option<Decimal>,
}

pub enum BudgetItem {
    Header(String),
    Category(CategorySum),
}

const HEADER_PREFIX: &str = "=";

pub fn is_header_entry(s: &str) -> bool {
    s.starts_with(HEADER_PREFIX)
}

pub fn header_name(s: &str) -> &str {
    s.strip_prefix(HEADER_PREFIX).unwrap_or(s)
}

pub fn make_header_entry(name: &str) -> String {
    format!("{}{}", HEADER_PREFIX, name)
}

fn extract_month(date: &str) -> String {
    date.get(0..7).unwrap_or("").to_string()
}

pub struct BudgetView {
    pub months: Vec<String>,
    pub selected_month_idx: usize,
    pub month_scroll_offset: usize,
    pub category_order: Vec<String>,
    pub hidden_categories: Vec<String>,
    pub items: Vec<BudgetItem>,
    pub table_state: TableState,
    pub scroll_state: ScrollbarState,
    pub allowances: HashMap<String, Decimal>,
}

impl BudgetView {
    pub fn new(transactions: &[Transaction], archived: &[String], category_order: Vec<String>, allowances: HashMap<String, Decimal>, hidden_categories: Vec<String>) -> Self {
        let mut months: Vec<String> = transactions
            .iter()
            .filter(|t| !archived.contains(&t.account_name))
            .map(|t| extract_month(&t.date))
            .collect();
        months.sort();
        months.dedup();
        months.reverse();

        let selected_month_idx = 0;
        let selected_month = months.first().map(|s| s.as_str()).unwrap_or("");
        let items = build_budget_items(transactions, selected_month, archived, &category_order, &allowances, &hidden_categories);

        let mut table_state = TableState::default();
        if !items.is_empty() {
            table_state.select(Some(0));
        }

        let len = items.len();

        Self {
            months,
            selected_month_idx,
            month_scroll_offset: 0,
            category_order,
            hidden_categories,
            items,
            table_state,
            scroll_state: ScrollbarState::new(len),
            allowances,
        }
    }

    pub fn next_month(&mut self, transactions: &[Transaction], archived: &[String]) {
        if self.selected_month_idx + 1 < self.months.len() {
            self.selected_month_idx += 1;
            self.update_items(transactions, archived);
        }
    }

    pub fn previous_month(&mut self, transactions: &[Transaction], archived: &[String]) {
        if self.selected_month_idx > 0 {
            self.selected_month_idx -= 1;
            self.update_items(transactions, archived);
        }
    }

    pub fn selected_month(&self) -> &str {
        self.months.get(self.selected_month_idx).map(|s| s.as_str()).unwrap_or("")
    }

    pub fn ensure_month_visible(&mut self, visible_count: usize) {
        if visible_count == 0 {
            return;
        }
        if self.selected_month_idx < self.month_scroll_offset {
            self.month_scroll_offset = self.selected_month_idx;
        } else if self.selected_month_idx >= self.month_scroll_offset + visible_count {
            self.month_scroll_offset = self.selected_month_idx - visible_count + 1;
        }
    }

    fn update_items(&mut self, transactions: &[Transaction], archived: &[String]) {
        let month = self.selected_month();
        self.items = build_budget_items(transactions, month, archived, &self.category_order, &self.allowances, &self.hidden_categories);
        self.scroll_state = ScrollbarState::new(self.items.len());
        let selected = self.table_state.selected().unwrap_or(0);
        if !self.items.is_empty() {
            self.table_state.select(Some(selected.min(self.items.len() - 1)));
        } else {
            self.table_state.select(None);
        }
    }

    pub fn next(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => (i + 1).min(self.items.len() - 1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    pub fn previous(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn order_key_for_item(&self, item: &BudgetItem) -> String {
        match item {
            BudgetItem::Header(name) => make_header_entry(name),
            BudgetItem::Category(sum) => sum.category.clone(),
        }
    }

    pub fn move_down(&mut self, transactions: &[Transaction], archived: &[String]) {
        let Some(selected) = self.table_state.selected() else { return };
        if selected + 1 >= self.items.len() {
            return;
        }

        self.ensure_order_complete();
        let key = self.order_key_for_item(&self.items[selected]);
        let next_key = self.order_key_for_item(&self.items[selected + 1]);

        if let (Some(pos), Some(next_pos)) = (
            self.category_order.iter().position(|c| c == &key),
            self.category_order.iter().position(|c| c == &next_key),
        ) {
            self.category_order.swap(pos, next_pos);
            self.update_items(transactions, archived);
            self.table_state.select(Some(selected + 1));
            self.scroll_state = self.scroll_state.position(selected + 1);
        }
    }

    pub fn move_up(&mut self, transactions: &[Transaction], archived: &[String]) {
        let Some(selected) = self.table_state.selected() else { return };
        if selected == 0 {
            return;
        }

        self.ensure_order_complete();
        let key = self.order_key_for_item(&self.items[selected]);
        let prev_key = self.order_key_for_item(&self.items[selected - 1]);

        if let (Some(pos), Some(prev_pos)) = (
            self.category_order.iter().position(|c| c == &key),
            self.category_order.iter().position(|c| c == &prev_key),
        ) {
            self.category_order.swap(pos, prev_pos);
            self.update_items(transactions, archived);
            self.table_state.select(Some(selected - 1));
            self.scroll_state = self.scroll_state.position(selected - 1);
        }
    }

    fn ensure_order_complete(&mut self) {
        for item in &self.items {
            let key = match item {
                BudgetItem::Header(name) => make_header_entry(name),
                BudgetItem::Category(sum) => sum.category.clone(),
            };
            if !self.category_order.contains(&key) {
                self.category_order.push(key);
            }
        }
    }

    pub fn add_header(&mut self, name: String, transactions: &[Transaction], archived: &[String]) {
        let header_key = make_header_entry(&name);
        if self.category_order.contains(&header_key) {
            return;
        }

        self.ensure_order_complete();
        let insert_pos = self.table_state.selected().unwrap_or(0);

        if let Some(item) = self.items.get(insert_pos) {
            let item_key = self.order_key_for_item(item);
            if let Some(order_pos) = self.category_order.iter().position(|c| c == &item_key) {
                self.category_order.insert(order_pos, header_key);
            } else {
                self.category_order.push(header_key);
            }
        } else {
            self.category_order.push(header_key);
        }

        self.update_items(transactions, archived);
    }

    pub fn delete_header(&mut self, transactions: &[Transaction], archived: &[String]) -> bool {
        let Some(selected) = self.table_state.selected() else { return false };
        let Some(item) = self.items.get(selected) else { return false };

        if let BudgetItem::Header(name) = item {
            let key = make_header_entry(name);
            if let Some(pos) = self.category_order.iter().position(|c| c == &key) {
                self.category_order.remove(pos);
                self.update_items(transactions, archived);
                return true;
            }
        }
        false
    }

    pub fn selected_category(&self) -> Option<&str> {
        self.table_state.selected()
            .and_then(|i| self.items.get(i))
            .and_then(|item| match item {
                BudgetItem::Category(cs) => Some(cs.category.as_str()),
                BudgetItem::Header(_) => None,
            })
    }

    pub fn set_allowance(&mut self, category: &str, amount: Decimal) {
        self.allowances.insert(category.to_string(), amount);
        for item in &mut self.items {
            if let BudgetItem::Category(cs) = item {
                if cs.category == category {
                    cs.allowance = Some(amount);
                    break;
                }
            }
        }
    }

    pub fn update_allowances(&mut self, allowances: HashMap<String, Decimal>, transactions: &[Transaction], archived: &[String]) {
        self.allowances = allowances;
        self.update_items(transactions, archived);
    }

    pub fn toggle_hidden(&mut self, category: &str, transactions: &[Transaction], archived: &[String]) -> bool {
        let category = category.to_string();
        if let Some(pos) = self.hidden_categories.iter().position(|c| c == &category) {
            self.hidden_categories.remove(pos);
            self.update_items(transactions, archived);
            false
        } else {
            self.hidden_categories.push(category);
            self.update_items(transactions, archived);
            true
        }
    }
}

fn build_budget_items(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    category_order: &[String],
    allowances: &HashMap<String, Decimal>,
    hidden_categories: &[String],
) -> Vec<BudgetItem> {
    use std::collections::HashSet;

    let mut all_categories: HashSet<String> = HashSet::new();
    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        all_categories.insert(t.display_category().to_string());
    }

    let mut category_map: HashMap<String, (Decimal, Decimal)> = HashMap::new();
    for category in &all_categories {
        category_map.insert(category.clone(), (Decimal::ZERO, Decimal::ZERO));
    }

    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        if extract_month(&t.date) != month {
            continue;
        }

        let category = t.display_category().to_string();
        let (income, spending) = category_map.entry(category).or_insert((Decimal::ZERO, Decimal::ZERO));

        if t.amount >= Decimal::ZERO {
            *income += t.amount;
        } else {
            *spending += t.amount.abs();
        }
    }

    let mut sums: Vec<CategorySum> = category_map
        .into_iter()
        .map(|(category, (income, spending))| CategorySum {
            allowance: allowances.get(&category).copied(),
            category,
            income,
            spending,
        })
        .collect();

    sums.sort_by(|a, b| {
        let a_pos = category_order.iter().position(|c| c == &a.category);
        let b_pos = category_order.iter().position(|c| c == &b.category);
        match (a_pos, b_pos) {
            (Some(a_i), Some(b_i)) => a_i.cmp(&b_i),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => {
                let a_total = a.spending - a.income;
                let b_total = b.spending - b.income;
                b_total.cmp(&a_total)
            }
        }
    });

    let mut items: Vec<BudgetItem> = Vec::new();
    let mut hidden_items: Vec<BudgetItem> = Vec::new();
    let mut used_categories: HashSet<String> = HashSet::new();

    for entry in category_order {
        if is_header_entry(entry) {
            items.push(BudgetItem::Header(header_name(entry).to_string()));
        } else if let Some(sum) = sums.iter().find(|s| &s.category == entry) {
            let item = BudgetItem::Category(CategorySum {
                category: sum.category.clone(),
                income: sum.income,
                spending: sum.spending,
                allowance: sum.allowance,
            });
            if hidden_categories.contains(&sum.category) {
                hidden_items.push(item);
            } else {
                items.push(item);
            }
            used_categories.insert(sum.category.clone());
        }
    }

    for sum in sums {
        if !used_categories.contains(&sum.category) {
            if hidden_categories.contains(&sum.category) {
                hidden_items.push(BudgetItem::Category(sum));
            } else {
                items.push(BudgetItem::Category(sum));
            }
        }
    }

    if !hidden_items.is_empty() {
        items.push(BudgetItem::Header("Hidden".to_string()));
        items.extend(hidden_items);
    }

    items
}

impl super::Component for BudgetView {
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
            KeyCode::Char('h') | KeyCode::Left => Action::NavigateLeft,
            KeyCode::Char('l') | KeyCode::Right => Action::NavigateRight,
            KeyCode::Char('J') => Action::MoveDown,
            KeyCode::Char('K') => Action::MoveUp,
            KeyCode::Char('n') => Action::OpenHeaderEditor,
            KeyCode::Char('x') => Action::DeleteHeader,
            KeyCode::Char('b') => Action::OpenAllowanceEditor,
            KeyCode::Char('H') => Action::ToggleHidden,
            KeyCode::Enter => Action::ToggleCategoryPanel,
            _ => Action::Noop,
        }
    }

    fn update(&mut self, action: &Action, state: &mut AppState) -> Result<Option<Action>> {
        match action {
            Action::NavigateDown => {
                self.next();
            }
            Action::NavigateUp => {
                self.previous();
            }
            Action::NavigateLeft => {
                self.previous_month(&state.all_transactions, &state.archived_account_names);
            }
            Action::NavigateRight => {
                self.next_month(&state.all_transactions, &state.archived_account_names);
            }
            Action::MoveDown => {
                self.move_down(&state.all_transactions, &state.archived_account_names);
            }
            Action::MoveUp => {
                self.move_up(&state.all_transactions, &state.archived_account_names);
            }
            _ => {}
        }
        Ok(None)
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState, focused: bool) {
        let border_style = if focused {
            Style::new()
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let layout = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(0),
        ]).split(area);

        let available_width = layout[0].width.saturating_sub(2).saturating_sub(10) as usize;
        let month_width = MONTH_TAB_WIDTH;
        let max_visible_months = available_width / month_width;

        let total_months = self.months.len();
        let start_idx = self.month_scroll_offset;
        let end_idx = (start_idx + max_visible_months).min(total_months);

        let show_left_arrow = start_idx > 0;
        let show_right_arrow = end_idx < total_months;

        let selected_month = self.selected_month();
        let mut spans = Vec::new();
        if show_left_arrow {
            spans.push(ratatui::text::Span::styled(" ← ", Style::new().fg(Color::Yellow)));
        } else {
            spans.push(ratatui::text::Span::raw("   "));
        }

        for month in self.months.iter().skip(start_idx).take(end_idx - start_idx) {
            if month == selected_month {
                spans.push(ratatui::text::Span::styled(
                    format!(" {} ", month),
                    Style::new().fg(Color::Cyan).add_modifier(Modifier::REVERSED)
                ));
            } else {
                spans.push(ratatui::text::Span::styled(
                    format!(" {} ", month),
                    Style::new().fg(Color::DarkGray)
                ));
            }
        }

        if show_right_arrow {
            spans.push(ratatui::text::Span::styled(" → ", Style::new().fg(Color::Yellow)));
        }

        let tabs_text = Text::from(Line::from(spans));
        let tabs = Paragraph::new(tabs_text)
            .block(Block::default().borders(Borders::ALL).border_style(border_style).title(" Budget ").title_style(Style::new().bold()));
        frame.render_widget(tabs, layout[0]);

        let header = Row::new(vec![
            Cell::from("Category"),
            Cell::from("Income"),
            Cell::from("Spending"),
            Cell::from("Net"),
            Cell::from("Allowance"),
            Cell::from("Remaining"),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let rows: Vec<Row> = self.items.iter().map(|item| {
            match item {
                BudgetItem::Header(name) => {
                    Row::new(vec![
                        Cell::from(format!("= {} =", name)).style(Style::new().bold().fg(Color::Yellow)),
                        Cell::from(""),
                        Cell::from(""),
                        Cell::from(""),
                        Cell::from(""),
                        Cell::from(""),
                    ])
                }
                BudgetItem::Category(cs) => {
                    let net = cs.income - cs.spending;
                    let net_style = if net < Decimal::ZERO {
                        Style::new().fg(Color::Red)
                    } else {
                        Style::new().fg(Color::Green)
                    };

                    let allowance_text = cs.allowance
                        .map(|a| format!("{:>10.2}", a))
                        .unwrap_or_else(|| "         -".to_string());

                    let remaining_cell = if let Some(allowance) = cs.allowance {
                        let remaining = allowance - cs.spending;
                        let style = if remaining < Decimal::ZERO {
                            Style::new().fg(Color::Red)
                        } else {
                            Style::new().fg(Color::Green)
                        };
                        Cell::from(format!("{:>10.2}", remaining)).style(style)
                    } else {
                        Cell::from("         -")
                    };

                    let (category_name, category_style) = if cs.category.is_empty() {
                        ("Uncategorized", Style::new().fg(Color::Red))
                    } else {
                        (cs.category.as_str(), Style::new())
                    };

                    Row::new(vec![
                        Cell::from(format!("  {}", truncate(category_name, 28))).style(category_style),
                        Cell::from(format!("{:>10.2}", cs.income)).style(Style::new().fg(Color::Green)),
                        Cell::from(format!("{:>10.2}", cs.spending)).style(Style::new().fg(Color::Red)),
                        Cell::from(format!("{:>10.2}", net)).style(net_style),
                        Cell::from(allowance_text),
                        remaining_cell,
                    ])
                }
            }
        }).collect();

        let widths = [
            Constraint::Min(20),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
        ];

        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .block(Block::default().borders(Borders::ALL).border_style(border_style));

        frame.render_stateful_widget(table, layout[1], &mut self.table_state.clone());

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: layout[1].right().saturating_sub(1),
            y: layout[1].y + 1,
            width: 1,
            height: layout[1].height.saturating_sub(2),
        };

        frame.render_stateful_widget(scrollbar, scrollbar_area, &mut self.scroll_state.clone());
    }

    fn help_text(&self) -> &'static str {
        "h/l: month | j/k: navigate | b: allowance | n: header"
    }
}
