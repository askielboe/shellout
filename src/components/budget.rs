use std::collections::{HashMap, HashSet};

use chrono::Datelike;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Text},
    widgets::{Block, Borders, Cell, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, TableState},
    Frame,
};
use rust_decimal::Decimal;

use crate::action::BulkBudgetOption;
use crate::models::{CategoryTarget, ScheduledTransaction, Transaction};
use crate::navigation::{adjust_table_offset, ListNavigable, DEFAULT_VIEWPORT};
use crate::state::AppState;
use crate::utils::truncate;

const MONTH_TAB_WIDTH: usize = 10;
const AMOUNT_COLUMN_WIDTH: u16 = 12;
pub const DEFAULT_VISIBLE_MONTHS: usize = 8;
const EMPTY_AMOUNT: &str = "         -";

fn format_amount(value: Decimal) -> String {
    format!("{:>10.2}", value)
}

fn format_amount_or_dash(value: Decimal) -> String {
    if value == Decimal::ZERO {
        EMPTY_AMOUNT.to_string()
    } else {
        format_amount(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NeededUrgency {
    None,
    Future,
    Immediate,
}

#[derive(Clone)]
pub struct MonthStats {
    pub total_inflow: Decimal,
    pub total_budgeted: Decimal,
    pub total_needed: Decimal,
    pub total_overspent: Decimal,
    pub total_rollover: Decimal,
    pub transaction_count: usize,
}

impl MonthStats {
    pub fn difference(&self) -> Decimal {
        self.total_inflow - self.total_budgeted - self.total_overspent
    }

    pub fn available(&self) -> Decimal {
        self.total_rollover + self.total_inflow
    }
}

#[derive(Clone)]
pub struct CategorySum {
    pub category: String,
    pub rollover: Decimal,
    pub inflow: Decimal,
    pub outflow: Decimal,
    pub budget: Option<Decimal>,
    pub scheduled_due: Decimal,
    pub scheduled_savings_needed: Decimal,
    pub target_needed: Decimal,
    pub all_cleared: bool,
}

impl CategorySum {
    pub fn net(&self) -> Decimal {
        self.inflow - self.outflow
    }

    pub fn balance(&self) -> Decimal {
        self.net() + self.budget.unwrap_or(Decimal::ZERO)
    }

    pub fn needed(&self) -> Decimal {
        let required = self.scheduled_due.max(self.scheduled_savings_needed).max(self.target_needed);
        (required - self.net()).max(Decimal::ZERO)
    }

    pub fn needed_urgency(&self) -> NeededUrgency {
        if self.needed() <= Decimal::ZERO {
            NeededUrgency::None
        } else if self.scheduled_due > Decimal::ZERO && self.scheduled_due > self.net() {
            NeededUrgency::Immediate
        } else {
            NeededUrgency::Future
        }
    }
}

fn aggregate_category_sums(sums: &[&CategorySum]) -> CategorySum {
    let mut rollover = Decimal::ZERO;
    let mut inflow = Decimal::ZERO;
    let mut outflow = Decimal::ZERO;
    let mut budget = Decimal::ZERO;
    let mut has_budget = false;
    let mut scheduled_due = Decimal::ZERO;
    let mut scheduled_savings_needed = Decimal::ZERO;
    let mut target_needed = Decimal::ZERO;
    let mut all_cleared = true;

    for sum in sums {
        rollover += sum.rollover;
        inflow += sum.inflow;
        outflow += sum.outflow;
        if let Some(b) = sum.budget {
            budget += b;
            has_budget = true;
        }
        scheduled_due += sum.scheduled_due;
        scheduled_savings_needed += sum.scheduled_savings_needed;
        target_needed += sum.target_needed;
        all_cleared = all_cleared && sum.all_cleared;
    }

    CategorySum {
        category: String::new(),
        rollover,
        inflow,
        outflow,
        budget: if has_budget { Some(budget) } else { None },
        scheduled_due,
        scheduled_savings_needed,
        target_needed,
        all_cleared,
    }
}

pub enum BudgetItem {
    Header(String, Option<CategorySum>),
    Category(CategorySum),
}

pub enum BudgetClickAction {
    SelectRow,
    SelectMonth(usize),
    ToggleFold(String),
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

fn is_auto_generated_header(name: &str) -> bool {
    name == "Hidden" || name == "Ignored"
}

fn extract_month(date: &str) -> String {
    date.get(0..7).unwrap_or("").to_string()
}

fn increment_month(year: i32, month: u32) -> (i32, u32) {
    if month >= 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    }
}

fn parse_month(m: &str) -> Option<(i32, u32)> {
    let parts: Vec<&str> = m.split('-').collect();
    if parts.len() >= 2 {
        Some((parts[0].parse().ok()?, parts[1].parse().ok()?))
    } else {
        None
    }
}

fn current_month() -> String {
    let now = chrono::Local::now();
    format!("{}-{:02}", now.year(), now.month())
}

fn generate_future_months(from_month: &str, count: usize) -> Vec<String> {
    let Some((mut year, mut month)) = parse_month(from_month) else {
        return vec![];
    };

    let mut result = Vec::with_capacity(count);
    for _ in 0..count {
        (year, month) = increment_month(year, month);
        result.push(format!("{}-{:02}", year, month));
    }
    result
}

pub fn is_future_month(month: &str, current: &str) -> bool {
    month > current
}

fn calculate_cleared_months(
    transactions: &[Transaction],
    months: &[String],
    archived: &[String],
    budget_start_date: Option<&str>,
) -> HashSet<String> {
    let mut cleared = HashSet::new();
    for month in months {
        let mut has_transactions = false;
        let mut all_cleared = true;
        for t in transactions {
            if archived.contains(&t.account_name) {
                continue;
            }
            if !t.is_on_or_after(budget_start_date) {
                continue;
            }
            if t.effective_month() != *month {
                continue;
            }
            has_transactions = true;
            if !t.cleared && !t.reconciled {
                all_cleared = false;
                break;
            }
        }
        if has_transactions && all_cleared {
            cleared.insert(month.clone());
        }
    }
    cleared
}

fn calculate_month_stats(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    budgets: &HashMap<String, Decimal>,
    ignored_categories: &[String],
    budget_start_date: Option<&str>,
) -> MonthStats {
    let mut total_inflow = Decimal::ZERO;
    let mut transaction_count = 0;

    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        if !t.is_on_or_after(budget_start_date) {
            continue;
        }
        if t.effective_month() != month {
            continue;
        }
        let category = t.display_category();
        if ignored_categories.contains(&category.to_string()) {
            continue;
        }
        transaction_count += 1;
        if t.amount > Decimal::ZERO {
            total_inflow += t.amount;
        }
    }

    let total_budgeted: Decimal = budgets
        .iter()
        .filter(|(cat, _)| !ignored_categories.contains(cat))
        .map(|(_, v)| *v)
        .sum();

    MonthStats {
        total_inflow,
        total_budgeted,
        total_needed: Decimal::ZERO,
        total_overspent: Decimal::ZERO,
        total_rollover: Decimal::ZERO,
        transaction_count,
    }
}

fn calculate_complete_stats(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    budgets: &HashMap<String, Decimal>,
    ignored_categories: &[String],
    items: &[BudgetItem],
    total_overspent: Decimal,
    total_rollover: Decimal,
    budget_start_date: Option<&str>,
) -> MonthStats {
    let mut stats = calculate_month_stats(transactions, month, archived, budgets, ignored_categories, budget_start_date);
    stats.total_overspent = total_overspent;
    stats.total_rollover = total_rollover;
    stats.total_needed = items
        .iter()
        .filter_map(|item| match item {
            BudgetItem::Category(cs) if !ignored_categories.contains(&cs.category) => {
                Some(cs.needed())
            }
            _ => None,
        })
        .sum();
    stats
}

pub struct BudgetView {
    pub months: Vec<String>,
    pub current_month: String,
    pub selected_month_idx: usize,
    pub month_scroll_offset: usize,
    pub category_order: Vec<String>,
    pub hidden_categories: Vec<String>,
    pub ignored_categories: Vec<String>,
    pub rollover_disabled_categories: Vec<String>,
    pub folded_headers: Vec<String>,
    pub items: Vec<BudgetItem>,
    pub table_state: TableState,
    pub scroll_state: ScrollbarState,
    pub all_budgets: HashMap<String, HashMap<String, Decimal>>,
    pub schedules: Vec<ScheduledTransaction>,
    pub targets: Vec<CategoryTarget>,
    pub stats: MonthStats,
    pub budget_start_date: Option<String>,
    viewport_height: usize,
    rollover_cache: HashMap<String, RolloverResult>,
    cleared_months: HashSet<String>,
}

impl BudgetView {
    pub fn new(
        transactions: &[Transaction],
        archived: &[String],
        category_order: Vec<String>,
        all_budgets: HashMap<String, HashMap<String, Decimal>>,
        hidden_categories: Vec<String>,
        ignored_categories: Vec<String>,
        rollover_disabled_categories: Vec<String>,
        folded_headers: Vec<String>,
        schedules: Vec<ScheduledTransaction>,
        targets: Vec<CategoryTarget>,
        budget_start_date: Option<String>,
    ) -> Self {
        let category_order: Vec<String> = category_order
            .into_iter()
            .filter(|e| !is_header_entry(e) || !is_auto_generated_header(header_name(e)))
            .collect();
        let mut folded_headers = folded_headers;
        if !folded_headers.contains(&"Hidden".to_string()) {
            folded_headers.push("Hidden".to_string());
        }
        let cur_month = current_month();

        let mut months: Vec<String> = transactions
            .iter()
            .filter(|t| !archived.contains(&t.account_name))
            .filter(|t| budget_start_date.as_ref().map_or(true, |start| t.date.as_str() >= start.as_str()))
            .map(|t| extract_month(&t.date))
            .collect();
        months.push(cur_month.clone());
        months.sort();
        months.dedup();

        let latest_month = months.last().cloned().unwrap_or_else(|| cur_month.clone());
        let future_months = generate_future_months(&latest_month, 12);
        months.extend(future_months);
        months.dedup();

        let selected_month_idx = months.iter().position(|m| m == &cur_month).unwrap_or(0);
        let month_scroll_offset = selected_month_idx.saturating_sub(DEFAULT_VISIBLE_MONTHS / 2);
        let selected_month = months.get(selected_month_idx).map(|s| s.as_str()).unwrap_or("");
        let rollover_cache = build_rollover_cache(transactions, archived, &all_budgets, budget_start_date.as_deref(), &rollover_disabled_categories);
        let (items, total_overspent) = build_budget_items(transactions, selected_month, archived, &category_order, &all_budgets, &hidden_categories, &ignored_categories, &folded_headers, &schedules, &targets, &rollover_cache, budget_start_date.as_deref());

        let mut table_state = TableState::default();
        if !items.is_empty() {
            table_state.select(Some(0));
        }

        let len = items.len();
        let current_budgets = all_budgets.get(selected_month).cloned().unwrap_or_default();
        let total_rollover = rollover_cache.get(selected_month).map(|r| r.total_rollover).unwrap_or(Decimal::ZERO);
        let stats = calculate_complete_stats(transactions, selected_month, archived, &current_budgets, &ignored_categories, &items, total_overspent, total_rollover, budget_start_date.as_deref());
        let cleared_months = calculate_cleared_months(transactions, &months, archived, budget_start_date.as_deref());

        Self {
            months,
            current_month: cur_month,
            selected_month_idx,
            month_scroll_offset,
            category_order,
            hidden_categories,
            ignored_categories,
            rollover_disabled_categories,
            folded_headers,
            items,
            table_state,
            scroll_state: ScrollbarState::new(len),
            all_budgets: all_budgets,
            schedules,
            targets,
            stats,
            budget_start_date,
            viewport_height: DEFAULT_VIEWPORT,
            rollover_cache,
            cleared_months,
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

    pub fn go_to_current_month(&mut self, transactions: &[Transaction], archived: &[String]) {
        let month = self.current_month.clone();
        self.go_to_month(&month, transactions, archived);
    }

    pub fn go_to_month(&mut self, month: &str, transactions: &[Transaction], archived: &[String]) {
        if let Some(idx) = self.months.iter().position(|m| m == month) {
            self.selected_month_idx = idx;
            self.month_scroll_offset = idx.saturating_sub(DEFAULT_VISIBLE_MONTHS / 2);
            self.update_items(transactions, archived);
        }
    }

    pub fn select_month_by_index(&mut self, idx: usize, transactions: &[Transaction], archived: &[String]) {
        if idx < self.months.len() {
            self.selected_month_idx = idx;
            self.update_items(transactions, archived);
        }
    }

    pub fn refresh(&mut self, transactions: &[Transaction], archived: &[String]) {
        self.rollover_cache = build_rollover_cache(transactions, archived, &self.all_budgets, self.budget_start_date.as_deref(), &self.rollover_disabled_categories);
        self.cleared_months = calculate_cleared_months(transactions, &self.months, archived, self.budget_start_date.as_deref());
        self.update_items(transactions, archived);
    }

    fn update_items(&mut self, transactions: &[Transaction], archived: &[String]) {
        let month = self.selected_month().to_string();
        let (items, total_overspent) = build_budget_items(transactions, &month, archived, &self.category_order, &self.all_budgets, &self.hidden_categories, &self.ignored_categories, &self.folded_headers, &self.schedules, &self.targets, &self.rollover_cache, self.budget_start_date.as_deref());
        self.items = items;
        let current_budgets = self.all_budgets.get(&month).cloned().unwrap_or_default();
        let total_rollover = self.rollover_cache.get(&month).map(|r| r.total_rollover).unwrap_or(Decimal::ZERO);
        self.stats = calculate_complete_stats(transactions, &month, archived, &current_budgets, &self.ignored_categories, &self.items, total_overspent, total_rollover, self.budget_start_date.as_deref());
        self.scroll_state = ScrollbarState::new(self.items.len());
        let selected = self.table_state.selected().unwrap_or(0);
        if !self.items.is_empty() {
            self.table_state.select(Some(selected.min(self.items.len() - 1)));
        } else {
            self.table_state.select(None);
        }
    }

    pub fn ensure_selected_visible(&mut self, max_visible: usize) {
        if max_visible == 0 {
            return;
        }
        if self.selected_month_idx < self.month_scroll_offset {
            self.month_scroll_offset = self.selected_month_idx;
        } else if self.selected_month_idx >= self.month_scroll_offset + max_visible {
            self.month_scroll_offset = self.selected_month_idx.saturating_sub(max_visible - 1);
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
        self.adjust_scroll(i);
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
        self.adjust_scroll(i);
    }

    pub fn page_down(&mut self, page_size: usize) {
        if self.items.is_empty() {
            return;
        }
        let current_offset = self.table_state.offset();
        let i = match self.table_state.selected() {
            Some(i) => (i + page_size).min(self.items.len() - 1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
        let new_offset = (current_offset + page_size).min(self.items.len().saturating_sub(1));
        *self.table_state.offset_mut() = new_offset;
    }

    pub fn page_up(&mut self, page_size: usize) {
        if self.items.is_empty() {
            return;
        }
        let current_offset = self.table_state.offset();
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(page_size),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
        let new_offset = current_offset.saturating_sub(page_size);
        *self.table_state.offset_mut() = new_offset;
    }

    fn adjust_scroll(&mut self, new_selection: usize) {
        adjust_table_offset(&mut self.table_state, new_selection, self.viewport_height);
    }

    fn order_key_for_item(&self, item: &BudgetItem) -> String {
        match item {
            BudgetItem::Header(name, _) => make_header_entry(name),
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
                BudgetItem::Header(name, _) => {
                    if is_auto_generated_header(name) {
                        continue;
                    }
                    make_header_entry(name)
                }
                BudgetItem::Category(sum) => sum.category.clone(),
            };
            if !self.category_order.contains(&key) {
                self.category_order.push(key);
            }
        }
    }

    pub fn add_header(&mut self, name: String, transactions: &[Transaction], archived: &[String]) {
        self.add_item(make_header_entry(&name), transactions, archived);
    }

    pub fn add_category(&mut self, name: String, transactions: &[Transaction], archived: &[String]) {
        self.add_item(name, transactions, archived);
    }

    fn add_item(&mut self, key: String, transactions: &[Transaction], archived: &[String]) {
        if self.category_order.contains(&key) {
            return;
        }

        self.ensure_order_complete();
        let insert_pos = self.table_state.selected().unwrap_or(0);

        if let Some(item) = self.items.get(insert_pos) {
            let item_key = self.order_key_for_item(item);
            if let Some(order_pos) = self.category_order.iter().position(|c| c == &item_key) {
                self.category_order.insert(order_pos, key);
            } else {
                self.category_order.push(key);
            }
        } else {
            self.category_order.push(key);
        }

        self.update_items(transactions, archived);
    }

    pub fn delete_header(&mut self, transactions: &[Transaction], archived: &[String]) -> Option<String> {
        let Some(selected) = self.table_state.selected() else { return None };
        let Some(item) = self.items.get(selected) else { return None };

        if let BudgetItem::Header(name, _) = item {
            let name = name.clone();
            let key = make_header_entry(&name);
            if let Some(pos) = self.category_order.iter().position(|c| c == &key) {
                self.category_order.remove(pos);
                self.folded_headers.retain(|h| h != &name);
                self.update_items(transactions, archived);
                return Some(name);
            }
        }
        None
    }

    pub fn delete_category(&mut self, category: &str, transactions: &[Transaction], archived: &[String]) {
        self.category_order.retain(|c| c != category);
        self.hidden_categories.retain(|c| c != category);
        self.ignored_categories.retain(|c| c != category);
        self.update_items(transactions, archived);
    }

    pub fn rename_category(&mut self, old_name: &str, new_name: &str) {
        fn rename_in_list(list: &mut [String], old: &str, new: &str) {
            for item in list {
                if item == old {
                    *item = new.to_string();
                }
            }
        }
        rename_in_list(&mut self.category_order, old_name, new_name);
        rename_in_list(&mut self.hidden_categories, old_name, new_name);
        rename_in_list(&mut self.ignored_categories, old_name, new_name);
        rename_in_list(&mut self.rollover_disabled_categories, old_name, new_name);
        for target in &mut self.targets {
            if target.category_name == old_name {
                target.category_name = new_name.to_string();
                target.id = format!("target-{}", new_name);
            }
        }
        for (_, month_budgets) in &mut self.all_budgets {
            if let Some(amount) = month_budgets.remove(old_name) {
                month_budgets.insert(new_name.to_string(), amount);
            }
        }
    }

    pub fn rename_header(&mut self, old_name: &str, new_name: &str) {
        let old_key = make_header_entry(old_name);
        let new_key = make_header_entry(new_name);
        for item in &mut self.category_order {
            if *item == old_key {
                *item = new_key.clone();
            }
        }
        for header in &mut self.folded_headers {
            if *header == old_name {
                *header = new_name.to_string();
            }
        }
        for item in &mut self.items {
            if let BudgetItem::Header(name, _) = item {
                if *name == old_name {
                    *name = new_name.to_string();
                }
            }
        }
    }

    pub fn selected_category(&self) -> Option<&str> {
        self.table_state.selected()
            .and_then(|i| self.items.get(i))
            .and_then(|item| match item {
                BudgetItem::Category(cs) => Some(cs.category.as_str()),
                BudgetItem::Header(_, _) => None,
            })
    }

    pub fn selected_header(&self) -> Option<&str> {
        self.table_state.selected()
            .and_then(|i| self.items.get(i))
            .and_then(|item| match item {
                BudgetItem::Header(name, _) => Some(name.as_str()),
                BudgetItem::Category(_) => None,
            })
    }

    pub fn selected_category_sum(&self) -> Option<&CategorySum> {
        self.table_state.selected()
            .and_then(|i| self.items.get(i))
            .and_then(|item| match item {
                BudgetItem::Category(cs) => Some(cs),
                BudgetItem::Header(_, _) => None,
            })
    }

    #[allow(dead_code)]
    pub fn is_header_folded(&self, name: &str) -> bool {
        self.folded_headers.contains(&name.to_string())
    }

    pub fn toggle_fold(&mut self, header: &str, transactions: &[Transaction], archived: &[String]) -> bool {
        let header = header.to_string();
        if let Some(pos) = self.folded_headers.iter().position(|h| h == &header) {
            self.folded_headers.remove(pos);
            self.update_items(transactions, archived);
            false
        } else {
            self.folded_headers.push(header);
            self.update_items(transactions, archived);
            true
        }
    }

    pub fn set_budget(&mut self, category: &str, amount: Decimal) {
        let month = self.selected_month().to_string();
        self.all_budgets.entry(month).or_default().insert(category.to_string(), amount);
        for item in &mut self.items {
            if let BudgetItem::Category(cs) = item {
                if cs.category == category {
                    cs.budget = Some(amount);
                    break;
                }
            }
        }
    }

    pub fn clear_budget(&mut self, category: &str) {
        let month = self.selected_month().to_string();
        if let Some(budgets) = self.all_budgets.get_mut(&month) {
            budgets.remove(category);
        }
        for item in &mut self.items {
            if let BudgetItem::Category(cs) = item {
                if cs.category == category {
                    cs.budget = None;
                    break;
                }
            }
        }
    }

    pub fn update_budgets(&mut self, all_budgets: HashMap<String, HashMap<String, Decimal>>, transactions: &[Transaction], archived: &[String]) {
        self.all_budgets = all_budgets;
        self.rollover_cache = build_rollover_cache(transactions, archived, &self.all_budgets, self.budget_start_date.as_deref(), &self.rollover_disabled_categories);
        self.update_items(transactions, archived);
    }

    pub fn update_targets(&mut self, targets: Vec<CategoryTarget>, transactions: &[Transaction], archived: &[String]) {
        self.targets = targets;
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

    pub fn toggle_ignored(&mut self, category: &str, transactions: &[Transaction], archived: &[String]) -> bool {
        let category = category.to_string();
        if let Some(pos) = self.ignored_categories.iter().position(|c| c == &category) {
            self.ignored_categories.remove(pos);
            self.update_items(transactions, archived);
            false
        } else {
            if let Some(pos) = self.hidden_categories.iter().position(|c| c == &category) {
                self.hidden_categories.remove(pos);
            }
            self.ignored_categories.push(category);
            self.update_items(transactions, archived);
            true
        }
    }

    pub fn toggle_rollover(&mut self, category: &str, transactions: &[Transaction], archived: &[String]) -> bool {
        let category = category.to_string();
        if let Some(pos) = self.rollover_disabled_categories.iter().position(|c| c == &category) {
            self.rollover_disabled_categories.remove(pos);
            self.rollover_cache = build_rollover_cache(transactions, archived, &self.all_budgets, self.budget_start_date.as_deref(), &self.rollover_disabled_categories);
            self.update_items(transactions, archived);
            false
        } else {
            self.rollover_disabled_categories.push(category);
            self.rollover_cache = build_rollover_cache(transactions, archived, &self.all_budgets, self.budget_start_date.as_deref(), &self.rollover_disabled_categories);
            self.update_items(transactions, archived);
            true
        }
    }

    pub fn get_bulk_budget_assignments(&self, option: BulkBudgetOption) -> Vec<(String, Decimal)> {
        match option {
            BulkBudgetOption::AssignedLastMonth => {
                let prev_month = if self.selected_month_idx > 0 {
                    &self.months[self.selected_month_idx - 1]
                } else {
                    return vec![];
                };
                self.all_budgets
                    .get(prev_month)
                    .map(|budgets| {
                        budgets
                            .iter()
                            .map(|(cat, amount)| (cat.clone(), *amount))
                            .collect()
                    })
                    .unwrap_or_default()
            }
            BulkBudgetOption::AverageAssigned => {
                let mut category_totals: HashMap<String, (Decimal, usize)> = HashMap::new();
                for budgets in self.all_budgets.values() {
                    for (cat, amount) in budgets {
                        let entry = category_totals.entry(cat.clone()).or_insert((Decimal::ZERO, 0));
                        entry.0 += amount;
                        entry.1 += 1;
                    }
                }
                category_totals
                    .into_iter()
                    .filter(|(_, (_, count))| *count > 0)
                    .map(|(cat, (total, count))| {
                        (cat, (total / Decimal::from(count)).round_dp(2))
                    })
                    .collect()
            }
            BulkBudgetOption::Needed => {
                self.items
                    .iter()
                    .filter_map(|item| {
                        if let BudgetItem::Category(cs) = item {
                            let needed = cs.needed();
                            if needed > Decimal::ZERO {
                                Some((cs.category.clone(), needed))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    })
                    .collect()
            }
            BulkBudgetOption::Net => {
                self.items
                    .iter()
                    .filter_map(|item| {
                        if let BudgetItem::Category(cs) = item {
                            let net = cs.net();
                            if net != Decimal::ZERO {
                                Some((cs.category.clone(), -net))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    })
                    .collect()
            }
        }
    }

    pub fn center(&mut self) {
        if let Some(selected) = self.table_state.selected() {
            let half = DEFAULT_VIEWPORT / 2;
            let offset = selected.saturating_sub(half);
            *self.table_state.offset_mut() = offset;
        }
    }

    pub fn home(&mut self) {
        if !self.items.is_empty() {
            self.table_state.select(Some(0));
            self.scroll_state = self.scroll_state.position(0);
            *self.table_state.offset_mut() = 0;
        }
    }

    pub fn end(&mut self) {
        if !self.items.is_empty() {
            let last = self.items.len() - 1;
            self.table_state.select(Some(last));
            self.scroll_state = self.scroll_state.position(last);
            *self.table_state.offset_mut() = self.items.len().saturating_sub(self.viewport_height);
        }
    }

    pub fn set_viewport_height(&mut self, height: usize) {
        self.viewport_height = height;
    }

    pub fn handle_mouse_scroll(&mut self, delta: i16) {
        crate::navigation::scroll_table_viewport(
            &mut self.table_state,
            delta,
            self.items.len(),
            self.viewport_height,
        );
        self.scroll_state = self.scroll_state.position(self.table_state.offset());
    }

    pub fn handle_mouse_click(&mut self, col: u16, row: u16, area: Rect) -> Option<BudgetClickAction> {
        let month_tabs_row = area.y + 1;
        if row == month_tabs_row {
            let content_x = area.x + 1;
            if col < content_x {
                return None;
            }
            let rel_col = (col - content_x) as usize;
            let arrow_width = 3;
            if rel_col < arrow_width {
                return None;
            }
            let month_area_start = rel_col - arrow_width;
            let clicked_month_offset = month_area_start / MONTH_TAB_WIDTH;
            let month_idx = self.month_scroll_offset + clicked_month_offset;
            if month_idx < self.months.len() {
                return Some(BudgetClickAction::SelectMonth(month_idx));
            }
            return None;
        }

        let header_offset = 6;
        let content_start = area.y + header_offset;
        if row < content_start {
            return None;
        }
        let relative_row = (row - content_start) as usize;
        let scroll_offset = self.table_state.offset();
        let clicked_index = scroll_offset + relative_row;

        if clicked_index < self.items.len() {
            self.table_state.select(Some(clicked_index));
            self.scroll_state = self.scroll_state.position(clicked_index);

            if let Some(BudgetItem::Header(name, _)) = self.items.get(clicked_index) {
                let table_content_x = area.x + 1;
                if col >= table_content_x && col < table_content_x + 4 {
                    return Some(BudgetClickAction::ToggleFold(name.clone()));
                }
            }

            return Some(BudgetClickAction::SelectRow);
        }
        None
    }
}

impl ListNavigable for BudgetView {
    fn navigate_down(&mut self) {
        self.next();
    }

    fn navigate_up(&mut self) {
        self.previous();
    }

    fn page_down(&mut self, page_size: usize) {
        self.page_down(page_size);
    }

    fn page_up(&mut self, page_size: usize) {
        self.page_up(page_size);
    }

    fn home(&mut self) {
        self.home();
    }

    fn end(&mut self) {
        self.end();
    }

    fn center(&mut self) {
        self.center();
    }
}

fn calculate_scheduled_due(schedules: &[ScheduledTransaction], category: &str, month: &str) -> Decimal {
    schedules
        .iter()
        .filter(|s| s.category == category && s.next_date.starts_with(month))
        .filter(|s| s.amount < Decimal::ZERO)
        .map(|s| s.amount.abs())
        .sum()
}

fn calculate_scheduled_savings_needed(
    schedules: &[ScheduledTransaction],
    category: &str,
    current_month: &str,
    already_saved: Decimal,
) -> Decimal {
    let future_schedules: Vec<_> = schedules
        .iter()
        .filter(|s| s.category == category)
        .filter(|s| s.amount < Decimal::ZERO)
        .filter(|s| {
            let schedule_month = s.next_date.get(0..7).unwrap_or("");
            let months_remaining = months_between(current_month, schedule_month);
            months_remaining > 1
        })
        .collect();

    if future_schedules.is_empty() {
        return Decimal::ZERO;
    }

    let nearest = future_schedules
        .iter()
        .min_by_key(|s| &s.next_date)
        .unwrap();

    let target_month = nearest.next_date.get(0..7).unwrap_or("");
    let months_remaining = months_between(current_month, target_month);

    if months_remaining <= 0 {
        return Decimal::ZERO;
    }

    let amount_needed = nearest.amount.abs();
    let remaining_to_save = amount_needed - already_saved;

    if remaining_to_save <= Decimal::ZERO {
        return Decimal::ZERO;
    }

    (remaining_to_save / Decimal::from(months_remaining)).round_dp(2)
}

fn months_between(from: &str, to: &str) -> i32 {
    let Some((from_year, from_month)) = parse_month(from) else { return 0 };
    let Some((to_year, to_month)) = parse_month(to) else { return 0 };

    (to_year - from_year) * 12 + (to_month as i32 - from_month as i32)
}

fn calculate_target_needed(targets: &[CategoryTarget], category: &str, current_month: &str) -> Decimal {
    let Some(target) = targets.iter().find(|t| t.category_name == category) else {
        return Decimal::ZERO;
    };

    let remaining_to_save = target.target_amount - target.saved_amount;
    if remaining_to_save <= Decimal::ZERO {
        return Decimal::ZERO;
    }

    let target_month = target.target_date.get(0..7).unwrap_or("");
    let months_remaining = months_between(current_month, target_month);

    if months_remaining <= 0 {
        remaining_to_save
    } else {
        (remaining_to_save / Decimal::from(months_remaining)).round_dp(2)
    }
}

#[derive(Default)]
struct CategoryTotals {
    inflow: Decimal,
    outflow: Decimal,
    all_cleared: bool,
    has_transactions: bool,
}

impl CategoryTotals {
    fn new() -> Self {
        Self {
            all_cleared: true,
            ..Default::default()
        }
    }
}

fn calculate_monthly_totals(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    budget_start_date: Option<&str>,
) -> HashMap<String, CategoryTotals> {
    use std::collections::HashSet;

    let mut all_categories: HashSet<String> = HashSet::new();
    for t in transactions {
        if !archived.contains(&t.account_name) && t.is_on_or_after(budget_start_date) {
            all_categories.insert(t.display_category().to_string());
        }
    }

    let mut category_map: HashMap<String, CategoryTotals> = HashMap::new();
    for category in &all_categories {
        category_map.insert(category.clone(), CategoryTotals::new());
    }

    for t in transactions {
        if archived.contains(&t.account_name) || t.effective_month() != month || !t.is_on_or_after(budget_start_date) {
            continue;
        }
        let category = t.display_category().to_string();
        let totals = category_map.entry(category).or_insert_with(CategoryTotals::new);
        if t.amount >= Decimal::ZERO {
            totals.inflow += t.amount;
        } else {
            totals.outflow += t.amount.abs();
        }
        totals.has_transactions = true;
        if !t.cleared && !t.reconciled {
            totals.all_cleared = false;
        }
    }

    category_map
}

#[derive(Clone, Default)]
pub struct RolloverResult {
    pub rollovers: HashMap<String, Decimal>,
    pub total_overspent: Decimal,
    pub total_rollover: Decimal,
}

fn process_month_rollovers<S: std::hash::BuildHasher>(
    categories: &std::collections::HashSet<String, S>,
    rollovers: &mut HashMap<String, Decimal>,
    total_overspent: &mut Decimal,
    month_totals: &HashMap<String, CategoryTotals>,
    month_budgets: Option<&HashMap<String, Decimal>>,
) {
    for category in categories {
        let current_rollover = *rollovers.get(category).unwrap_or(&Decimal::ZERO);
        let budget = month_budgets
            .and_then(|a| a.get(category))
            .copied()
            .unwrap_or(Decimal::ZERO);
        let totals = month_totals.get(category);
        let inflow = totals.map(|t| t.inflow).unwrap_or(Decimal::ZERO);
        let outflow = totals.map(|t| t.outflow).unwrap_or(Decimal::ZERO);
        let net = inflow - outflow;
        let balance = net + budget;
        let new_rollover = current_rollover + balance;
        if new_rollover < Decimal::ZERO {
            *total_overspent += new_rollover.abs();
            rollovers.insert(category.clone(), Decimal::ZERO);
        } else {
            rollovers.insert(category.clone(), new_rollover);
        }
    }
}

fn apply_disabled_categories(
    rollovers: &mut HashMap<String, Decimal>,
    rollover_disabled_categories: &[String],
) -> Decimal {
    let mut total_rollover = Decimal::ZERO;
    for category in rollover_disabled_categories {
        if let Some(rollover) = rollovers.get(category) {
            total_rollover += *rollover;
            rollovers.insert(category.clone(), Decimal::ZERO);
        }
    }
    total_rollover
}

#[cfg(test)]
fn calculate_rollovers(
    transactions: &[Transaction],
    target_month: &str,
    archived: &[String],
    all_budgets: &HashMap<String, HashMap<String, Decimal>>,
    budget_start_date: Option<&str>,
    rollover_disabled_categories: &[String],
) -> RolloverResult {
    use std::collections::HashSet;

    let all_categories: HashSet<String> = transactions
        .iter()
        .filter(|t| !archived.contains(&t.account_name) && t.is_on_or_after(budget_start_date))
        .map(|t| t.display_category().to_string())
        .collect();

    let mut all_months: Vec<String> = transactions
        .iter()
        .filter(|t| !archived.contains(&t.account_name) && t.is_on_or_after(budget_start_date))
        .map(|t| extract_month(&t.date))
        .collect();
    all_months.sort();
    all_months.dedup();

    let mut rollovers: HashMap<String, Decimal> = HashMap::new();
    let mut total_overspent = Decimal::ZERO;
    let mut total_rollover = Decimal::ZERO;
    for category in &all_categories {
        rollovers.insert(category.clone(), Decimal::ZERO);
    }

    for month in &all_months {
        if month.as_str() >= target_month {
            break;
        }

        let month_totals = calculate_monthly_totals(transactions, month, archived, budget_start_date);
        process_month_rollovers(
            &all_categories,
            &mut rollovers,
            &mut total_overspent,
            &month_totals,
            all_budgets.get(month),
        );
        total_rollover = apply_disabled_categories(&mut rollovers, rollover_disabled_categories);
    }

    RolloverResult {
        rollovers,
        total_overspent,
        total_rollover,
    }
}

fn build_rollover_cache(
    transactions: &[Transaction],
    archived: &[String],
    all_budgets: &HashMap<String, HashMap<String, Decimal>>,
    budget_start_date: Option<&str>,
    rollover_disabled_categories: &[String],
) -> HashMap<String, RolloverResult> {
    use std::collections::HashSet;

    let all_categories: HashSet<String> = transactions
        .iter()
        .filter(|t| !archived.contains(&t.account_name) && t.is_on_or_after(budget_start_date))
        .map(|t| t.display_category().to_string())
        .collect();

    let mut all_months: Vec<String> = transactions
        .iter()
        .filter(|t| !archived.contains(&t.account_name) && t.is_on_or_after(budget_start_date))
        .map(|t| extract_month(&t.date))
        .collect();
    all_months.sort();
    all_months.dedup();

    let mut monthly_totals: HashMap<String, HashMap<String, CategoryTotals>> = HashMap::new();
    for month in &all_months {
        monthly_totals.insert(month.clone(), calculate_monthly_totals(transactions, month, archived, budget_start_date));
    }

    let mut cache: HashMap<String, RolloverResult> = HashMap::new();
    let mut rollovers: HashMap<String, Decimal> = HashMap::new();
    let mut total_overspent = Decimal::ZERO;
    let mut total_rollover = Decimal::ZERO;

    for category in &all_categories {
        rollovers.insert(category.clone(), Decimal::ZERO);
    }

    cache.insert(
        all_months.first().cloned().unwrap_or_default(),
        RolloverResult {
            rollovers: rollovers.clone(),
            total_overspent,
            total_rollover,
        },
    );

    for (i, month) in all_months.iter().enumerate() {
        let month_totals = monthly_totals.get(month).unwrap();
        process_month_rollovers(
            &all_categories,
            &mut rollovers,
            &mut total_overspent,
            month_totals,
            all_budgets.get(month),
        );
        total_rollover = apply_disabled_categories(&mut rollovers, rollover_disabled_categories);

        if let Some(next_month) = all_months.get(i + 1) {
            cache.insert(
                next_month.clone(),
                RolloverResult {
                    rollovers: rollovers.clone(),
                    total_overspent,
                    total_rollover,
                },
            );
        }
    }

    cache
}

fn create_category_sums(
    category_map: HashMap<String, CategoryTotals>,
    month: &str,
    budgets: &HashMap<String, Decimal>,
    rollovers: &HashMap<String, Decimal>,
    schedules: &[ScheduledTransaction],
    targets: &[CategoryTarget],
) -> Vec<CategorySum> {
    category_map
        .into_iter()
        .map(|(category, totals)| {
            let budget = budgets.get(&category).copied();
            let rollover = rollovers.get(&category).copied().unwrap_or(Decimal::ZERO);
            let scheduled_due = calculate_scheduled_due(schedules, &category, month);
            let net = totals.inflow - totals.outflow;
            let already_saved = net.max(Decimal::ZERO);
            let scheduled_savings_needed =
                calculate_scheduled_savings_needed(schedules, &category, month, already_saved);
            let target_needed = calculate_target_needed(targets, &category, month);
            let all_cleared = !totals.has_transactions || totals.all_cleared;
            CategorySum {
                budget,
                category,
                rollover,
                inflow: totals.inflow,
                outflow: totals.outflow,
                scheduled_due,
                scheduled_savings_needed,
                target_needed,
                all_cleared,
            }
        })
        .collect()
}

fn sort_category_sums(sums: &mut [CategorySum], category_order: &[String]) {
    sums.sort_by(|a, b| {
        let a_pos = category_order.iter().position(|c| c == &a.category);
        let b_pos = category_order.iter().position(|c| c == &b.category);
        match (a_pos, b_pos) {
            (Some(a_i), Some(b_i)) => a_i.cmp(&b_i),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => {
                let a_total = a.outflow - a.inflow;
                let b_total = b.outflow - b.inflow;
                b_total.cmp(&a_total)
            }
        }
    });
}

enum CategoryPlacement {
    Normal,
    Ignored,
    Hidden,
}

fn get_category_placement(
    category: &str,
    hidden_categories: &[String],
    ignored_categories: &[String],
) -> CategoryPlacement {
    if hidden_categories.contains(&category.to_string()) {
        CategoryPlacement::Hidden
    } else if ignored_categories.contains(&category.to_string()) {
        CategoryPlacement::Ignored
    } else {
        CategoryPlacement::Normal
    }
}

fn append_special_header(
    name: &str,
    special_items: Vec<BudgetItem>,
    folded_headers: &[String],
    items: &mut Vec<BudgetItem>,
) {
    if special_items.is_empty() {
        return;
    }
    let is_folded = folded_headers.contains(&name.to_string());
    let aggregate = if is_folded {
        let sums: Vec<&CategorySum> = special_items
            .iter()
            .filter_map(|item| match item {
                BudgetItem::Category(cs) => Some(cs),
                _ => None,
            })
            .collect();
        if !sums.is_empty() {
            Some(aggregate_category_sums(&sums))
        } else {
            None
        }
    } else {
        None
    };
    items.push(BudgetItem::Header(name.to_string(), aggregate));
    if !is_folded {
        items.extend(special_items);
    }
}

fn build_items_from_sums(
    sums: Vec<CategorySum>,
    category_order: &[String],
    hidden_categories: &[String],
    ignored_categories: &[String],
    folded_headers: &[String],
) -> Vec<BudgetItem> {
    use std::collections::HashSet;

    let mut items: Vec<BudgetItem> = Vec::new();
    let mut hidden_items: Vec<BudgetItem> = Vec::new();
    let mut ignored_items: Vec<BudgetItem> = Vec::new();
    let mut used_categories: HashSet<String> = HashSet::new();
    let mut current_header_folded = false;

    let place_item = |item: BudgetItem,
                      category: &str,
                      items: &mut Vec<BudgetItem>,
                      ignored_items: &mut Vec<BudgetItem>,
                      hidden_items: &mut Vec<BudgetItem>| {
        match get_category_placement(category, hidden_categories, ignored_categories) {
            CategoryPlacement::Hidden => hidden_items.push(item),
            CategoryPlacement::Ignored => ignored_items.push(item),
            CategoryPlacement::Normal => items.push(item),
        }
    };

    for (i, entry) in category_order.iter().enumerate() {
        if is_header_entry(entry) {
            let name = header_name(entry).to_string();
            if is_auto_generated_header(&name) {
                continue;
            }
            let is_folded = folded_headers.contains(&name);

            let aggregate = if is_folded {
                let mut folded_sums: Vec<&CategorySum> = Vec::new();
                for future_entry in category_order.iter().skip(i + 1) {
                    if is_header_entry(future_entry) {
                        break;
                    }
                    if let Some(sum) = sums.iter().find(|s| &s.category == future_entry) {
                        if matches!(get_category_placement(future_entry, hidden_categories, ignored_categories), CategoryPlacement::Normal) {
                            folded_sums.push(sum);
                        }
                    }
                }
                if !folded_sums.is_empty() {
                    Some(aggregate_category_sums(&folded_sums))
                } else {
                    None
                }
            } else {
                None
            };

            current_header_folded = is_folded;
            items.push(BudgetItem::Header(name, aggregate));
        } else if let Some(sum) = sums.iter().find(|s| &s.category == entry) {
            used_categories.insert(sum.category.clone());
            if current_header_folded {
                continue;
            }
            let item = BudgetItem::Category(sum.clone());
            place_item(item, &sum.category, &mut items, &mut ignored_items, &mut hidden_items);
        }
    }

    for sum in sums {
        if !used_categories.contains(&sum.category) {
            if current_header_folded {
                continue;
            }
            let category = sum.category.clone();
            place_item(BudgetItem::Category(sum), &category, &mut items, &mut ignored_items, &mut hidden_items);
        }
    }

    append_special_header("Ignored", ignored_items, folded_headers, &mut items);
    append_special_header("Hidden", hidden_items, folded_headers, &mut items);

    items
}

fn build_budget_items(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    category_order: &[String],
    all_budgets: &HashMap<String, HashMap<String, Decimal>>,
    hidden_categories: &[String],
    ignored_categories: &[String],
    folded_headers: &[String],
    schedules: &[ScheduledTransaction],
    targets: &[CategoryTarget],
    rollover_cache: &HashMap<String, RolloverResult>,
    budget_start_date: Option<&str>,
) -> (Vec<BudgetItem>, Decimal) {
    let mut category_map = calculate_monthly_totals(transactions, month, archived, budget_start_date);
    for entry in category_order {
        if !is_header_entry(entry) && !category_map.contains_key(entry) {
            category_map.insert(entry.clone(), CategoryTotals::new());
        }
    }
    let budgets = all_budgets.get(month).cloned().unwrap_or_default();
    let rollover_result = rollover_cache.get(month).cloned().unwrap_or_default();
    let mut sums = create_category_sums(category_map, month, &budgets, &rollover_result.rollovers, schedules, targets);
    sort_category_sums(&mut sums, category_order);
    let items = build_items_from_sums(sums, category_order, hidden_categories, ignored_categories, folded_headers);
    (items, rollover_result.total_overspent)
}

fn render_category_row(cs: &CategorySum, is_ignored: bool, rollover_disabled: bool) -> Row<'static> {
    let grey_style = Style::new().fg(Color::DarkGray);

    let net = cs.net();
    let net_style = if is_ignored {
        grey_style
    } else if net < Decimal::ZERO {
        Style::new().fg(Color::Red)
    } else {
        Style::new().fg(Color::Green)
    };

    let budget_text = cs.budget
        .map(|a| format!("{:>10.2}", a))
        .unwrap_or_else(|| "         -".to_string());

    let balance = cs.balance();

    let balance_cell = if is_ignored {
        let text = if cs.budget.is_some() {
            format!("{:>10.2}", balance)
        } else {
            "         -".to_string()
        };
        Cell::from(text).style(grey_style)
    } else if cs.budget.is_some() {
        let style = if balance < Decimal::ZERO {
            Style::new().fg(Color::Red)
        } else {
            Style::new().fg(Color::Green)
        };
        Cell::from(format!("{:>10.2}", balance)).style(style)
    } else {
        Cell::from("         -")
    };

    let needed = cs.needed();

    let needed_cell = if is_ignored {
        if needed == Decimal::ZERO {
            Cell::from("         -").style(grey_style)
        } else {
            Cell::from(format!("{:>10.2}", needed)).style(grey_style)
        }
    } else {
        let style = match cs.needed_urgency() {
            NeededUrgency::None => Style::new().fg(Color::Green),
            NeededUrgency::Immediate => Style::new().fg(Color::Red),
            NeededUrgency::Future => Style::new().fg(Color::Yellow),
        };
        if needed == Decimal::ZERO {
            Cell::from("         -").style(style)
        } else {
            Cell::from(format!("{:>10.2}", needed)).style(style)
        }
    };

    let (category_name, category_style) = if is_ignored {
        (cs.category.as_str(), grey_style)
    } else if cs.category.is_empty() {
        ("Uncategorized", Style::new().fg(Color::Red))
    } else {
        (cs.category.as_str(), Style::new())
    };

    let cleared_indicator = if cs.all_cleared { "✓" } else { " " };
    let rollover_indicator = if rollover_disabled { "Ø" } else { " " };

    let inflow_style = if is_ignored { grey_style } else { Style::new().fg(Color::Green) };
    let outflow_style = if is_ignored { grey_style } else { Style::new().fg(Color::Red) };
    let budget_style = if is_ignored { grey_style } else { Style::new() };

    let rollover_cell = if is_ignored {
        Cell::from(format!("{:>10.2}", cs.rollover)).style(grey_style)
    } else if cs.rollover == Decimal::ZERO {
        Cell::from("         -")
    } else {
        let style = if cs.rollover < Decimal::ZERO {
            Style::new().fg(Color::Red)
        } else {
            Style::new().fg(Color::Green)
        };
        Cell::from(format!("{:>10.2}", cs.rollover)).style(style)
    };

    Row::new(vec![
        Cell::from(format!("{}{} {}", cleared_indicator, rollover_indicator, truncate(category_name, 27))).style(category_style),
        rollover_cell,
        Cell::from(format!("{:>10.2}", cs.inflow)).style(inflow_style),
        Cell::from(format!("{:>10.2}", cs.outflow)).style(outflow_style),
        Cell::from(format!("{:>10.2}", net)).style(net_style),
        needed_cell,
        Cell::from(budget_text).style(budget_style),
        balance_cell,
    ])
}

fn render_header_row(name: &str, aggregate: &Option<CategorySum>) -> Row<'static> {
    let indicator = if aggregate.is_some() { "▶" } else { "▼" };
    let header_style = Style::new().bold().fg(Color::Yellow);

    if let Some(agg) = aggregate {
        let budget_text = agg.budget.map_or(EMPTY_AMOUNT.to_string(), format_amount);
        Row::new(vec![
            Cell::from(format!("{} {} ", indicator, name)).style(header_style),
            Cell::from(format_amount_or_dash(agg.rollover)).style(header_style),
            Cell::from(format_amount(agg.inflow)).style(header_style),
            Cell::from(format_amount(agg.outflow)).style(header_style),
            Cell::from(format_amount(agg.net())).style(header_style),
            Cell::from(format_amount_or_dash(agg.needed())).style(header_style),
            Cell::from(budget_text).style(header_style),
            Cell::from(format_amount_or_dash(agg.balance())).style(header_style),
        ])
    } else {
        Row::new(vec![
            Cell::from(format!("{} {} ", indicator, name)).style(header_style),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
        ])
    }
}

impl super::Component for BudgetView {
    fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState, focused: bool) {
        let border_style = if focused {
            Style::new()
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let layout = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Min(0),
        ]).split(area);

        let viewport_height = layout[2].height.saturating_sub(3) as usize;
        self.set_viewport_height(viewport_height);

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
            let is_future = is_future_month(month, &self.current_month);
            let is_current = month == &self.current_month;
            let is_cleared = self.cleared_months.contains(month);
            let style = if month == selected_month {
                if is_future {
                    Style::new().fg(Color::Magenta).add_modifier(Modifier::REVERSED)
                } else {
                    Style::new().fg(Color::Cyan).add_modifier(Modifier::REVERSED)
                }
            } else if is_current {
                Style::new().fg(Color::White).add_modifier(Modifier::UNDERLINED)
            } else if is_future {
                Style::new().fg(Color::Rgb(140, 110, 170))
            } else {
                Style::new().fg(Color::Gray)
            };
            let cleared_indicator = if is_cleared { "✓" } else { " " };
            spans.push(ratatui::text::Span::styled(format!("{}{} ", cleared_indicator, month), style));
        }

        if show_right_arrow {
            spans.push(ratatui::text::Span::styled(" → ", Style::new().fg(Color::Yellow)));
        }

        let tabs_text = Text::from(Line::from(spans));
        let tabs = Paragraph::new(tabs_text)
            .block(Block::default().borders(Borders::ALL).border_style(border_style).title(" Budget ").title_style(Style::new().bold()));
        frame.render_widget(tabs, layout[0]);

        let diff = self.stats.difference();
        let diff_style = if diff >= Decimal::ZERO {
            Style::new().fg(Color::Green)
        } else {
            Style::new().fg(Color::Red)
        };
        let needed_style = if self.stats.total_needed > Decimal::ZERO {
            Style::new().fg(Color::Yellow)
        } else {
            Style::new().fg(Color::Green)
        };
        let overspent_style = if self.stats.total_overspent > Decimal::ZERO {
            Style::new().fg(Color::Red)
        } else {
            Style::new().fg(Color::DarkGray)
        };
        let rollover_style = if self.stats.total_rollover > Decimal::ZERO {
            Style::new().fg(Color::Green)
        } else {
            Style::new().fg(Color::DarkGray)
        };
        let available = self.stats.available();
        let stats_spans = vec![
            ratatui::text::Span::styled(" Rollover: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(format!("{:.2}", self.stats.total_rollover), rollover_style),
            ratatui::text::Span::styled("  Inflow: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(format!("{:.2}", self.stats.total_inflow), Style::new().fg(Color::Green)),
            ratatui::text::Span::styled("  Available: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(format!("{:.2}", available), Style::new().fg(Color::Green)),
            ratatui::text::Span::styled("  Budgeted: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(format!("{:.2}", self.stats.total_budgeted), Style::new()),
            ratatui::text::Span::styled("  Overspent: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(format!("{:.2}", self.stats.total_overspent), overspent_style),
            ratatui::text::Span::styled("  Diff: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(format!("{:.2}", diff), diff_style),
            ratatui::text::Span::styled("  Needed: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(format!("{:.2}", self.stats.total_needed), needed_style),
            ratatui::text::Span::styled("  Transactions: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(format!("{}", self.stats.transaction_count), Style::new()),
        ];
        let stats_line = Paragraph::new(Line::from(stats_spans));
        frame.render_widget(stats_line, layout[1]);

        let header = Row::new(vec![
            Cell::from("Category"),
            Cell::from("Rollover"),
            Cell::from("Inflow"),
            Cell::from("Outflow"),
            Cell::from("Net"),
            Cell::from("Needed"),
            Cell::from("Budget"),
            Cell::from("Balance"),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let ignored_categories = &self.ignored_categories;
        let hidden_categories = &self.hidden_categories;
        let rows: Vec<Row> = self.items.iter().map(|item| {
            match item {
                BudgetItem::Header(name, aggregate) => render_header_row(name, aggregate),
                BudgetItem::Category(cs) => {
                    let is_greyed = ignored_categories.contains(&cs.category) || hidden_categories.contains(&cs.category);
                    let rollover_disabled = self.rollover_disabled_categories.contains(&cs.category);
                    render_category_row(cs, is_greyed, rollover_disabled)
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
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
        ];

        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .block(Block::default().borders(Borders::ALL).border_style(border_style));

        frame.render_stateful_widget(table, layout[2], &mut self.table_state);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: layout[2].right().saturating_sub(1),
            y: layout[2].y + 1,
            width: 1,
            height: layout[2].height.saturating_sub(2),
        };

        frame.render_stateful_widget(scrollbar, scrollbar_area, &mut self.scroll_state);
    }
}

#[cfg(test)]
fn calculate_category_sums(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    category_order: &[String],
) -> Vec<CategorySum> {
    let rollover_cache = build_rollover_cache(transactions, archived, &HashMap::new(), None, &[]);
    let (items, _) = build_budget_items(transactions, month, archived, category_order, &HashMap::new(), &[], &[], &[], &[], &[], &rollover_cache, None);
    items
        .into_iter()
        .filter_map(|item| match item {
            BudgetItem::Category(sum) => Some(sum),
            BudgetItem::Header(_, _) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::TestTransaction;
    use rust_decimal_macros::dec;

    fn tx(account: &str, date: &str, category: &str, amount: Decimal) -> Transaction {
        TestTransaction::new()
            .account(account)
            .date(date)
            .category(category)
            .amount(amount)
            .build()
    }

    #[test]
    fn test_extract_month() {
        assert_eq!(extract_month("2025-01-15"), "2025-01");
        assert_eq!(extract_month("2024-12-31T23:59:59"), "2024-12");
        assert_eq!(extract_month("2025"), "");
        assert_eq!(extract_month(""), "");
    }

    #[test]
    fn test_category_sum_net() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(100),
            inflow: dec!(500),
            outflow: dec!(300),
            budget: Some(dec!(200)),
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.net(), dec!(200));
    }

    #[test]
    fn test_category_sum_needed_with_scheduled() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(100),
            budget: Some(dec!(80)),
            scheduled_due: dec!(50),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.needed(), dec!(150));
    }

    #[test]
    fn test_category_sum_needed_zero_when_covered() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: dec!(150),
            outflow: dec!(100),
            budget: None,
            scheduled_due: dec!(50),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.needed(), Decimal::ZERO);
    }

    #[test]
    fn test_category_sum_needed_ignores_budget() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(50),
            budget: Some(dec!(200)),
            scheduled_due: dec!(100),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.needed(), dec!(150));
    }

    #[test]
    fn test_needed_urgency_none_when_covered() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: dec!(200),
            outflow: dec!(50),
            budget: Some(dec!(200)),
            scheduled_due: dec!(100),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.needed_urgency(), NeededUrgency::None);
    }

    #[test]
    fn test_needed_urgency_immediate_when_scheduled_due_exceeds_net() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(150),
            budget: Some(dec!(100)),
            scheduled_due: dec!(100),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.needed_urgency(), NeededUrgency::Immediate);
    }

    #[test]
    fn test_needed_urgency_future_when_only_future_needs() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(50),
            budget: Some(dec!(100)),
            scheduled_due: dec!(0),
            scheduled_savings_needed: dec!(100),
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.needed_urgency(), NeededUrgency::Future);
    }

    #[test]
    fn test_needed_urgency_future_when_target_not_met() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(50),
            budget: Some(dec!(100)),
            scheduled_due: dec!(0),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: dec!(100),
            all_cleared: false,
        };
        assert_eq!(cs.needed_urgency(), NeededUrgency::Future);
    }

    #[test]
    fn test_needed_zero_when_surplus_and_no_requirements() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: dec!(200),
            outflow: dec!(100),
            budget: Some(dec!(200)),
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.needed(), Decimal::ZERO);
    }

    #[test]
    fn test_needed_covers_deficit_even_without_requirements() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(100),
            budget: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.needed(), dec!(100));
    }

    #[test]
    fn test_needed_same_regardless_of_budget_value() {
        let cs_no_budget = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(50),
            budget: None,
            scheduled_due: dec!(100),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        let cs_with_budget = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(50),
            budget: Some(dec!(500)),
            scheduled_due: dec!(100),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs_no_budget.needed(), cs_with_budget.needed());
        assert_eq!(cs_no_budget.needed(), dec!(150));
    }

    #[test]
    fn test_effective_month_without_next_month_flag() {
        let t = tx("Checking", "2025-01-31", "Salary", dec!(1000));
        assert_eq!(t.effective_month(), "2025-01");
    }

    #[test]
    fn test_effective_month_with_next_month_flag() {
        let mut t = tx("Checking", "2025-01-31", "Salary", dec!(1000));
        t.next_month = true;
        assert_eq!(t.effective_month(), "2025-02");
    }

    #[test]
    fn test_effective_month_year_rollover() {
        let mut t = tx("Checking", "2025-12-31", "Salary", dec!(1000));
        t.next_month = true;
        assert_eq!(t.effective_month(), "2026-01");
    }

    #[test]
    fn test_calculate_category_sums_income_and_spending() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-01-16", "Food", dec!(-30)),
            tx("Checking", "2025-01-17", "Salary", dec!(1000)),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[], &[]);

        assert_eq!(sums.len(), 2);

        let food = sums.iter().find(|s| s.category == "Food").unwrap();
        assert_eq!(food.inflow, Decimal::ZERO);
        assert_eq!(food.outflow, dec!(80));

        let salary = sums.iter().find(|s| s.category == "Salary").unwrap();
        assert_eq!(salary.inflow, dec!(1000));
        assert_eq!(salary.outflow, Decimal::ZERO);
    }

    #[test]
    fn test_calculate_category_sums_excludes_archived() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Archived", "2025-01-16", "Food", dec!(-30)),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &vec!["Archived".to_string()], &[]);

        assert_eq!(sums.len(), 1);
        let food = &sums[0];
        assert_eq!(food.outflow, dec!(50));
    }

    #[test]
    fn test_calculate_category_sums_filters_by_month() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-02-15", "Food", dec!(-30)),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[], &[]);

        assert_eq!(sums.len(), 1);
        assert_eq!(sums[0].outflow, dec!(50));
    }

    #[test]
    fn test_calculate_category_sums_respects_next_month_flag() {
        let mut salary = tx("Checking", "2025-01-31", "Salary", dec!(5000));
        salary.next_month = true;
        let expense = tx("Checking", "2025-02-01", "Food", dec!(-100));
        let transactions = vec![salary, expense];

        let jan_sums = calculate_category_sums(&transactions, "2025-01", &[], &[]);
        assert!(jan_sums.iter().all(|s| s.inflow == Decimal::ZERO), "Salary should not count in Jan");

        let feb_sums = calculate_category_sums(&transactions, "2025-02", &[], &[]);
        let salary_sum = feb_sums.iter().find(|s| s.category == "Salary").unwrap();
        assert_eq!(salary_sum.inflow, dec!(5000), "Salary should count in Feb");
    }

    #[test]
    fn test_calculate_month_stats_respects_next_month_flag() {
        let mut salary = tx("Checking", "2025-01-31", "Salary", dec!(5000));
        salary.next_month = true;
        let expense = tx("Checking", "2025-02-01", "Food", dec!(-100));
        let transactions = vec![salary, expense];
        let budgets = HashMap::new();

        let jan_stats = calculate_month_stats(&transactions, "2025-01", &[], &budgets, &[], None);
        assert_eq!(jan_stats.total_inflow, Decimal::ZERO, "Salary should not count in Jan stats");
        assert_eq!(jan_stats.transaction_count, 0, "No transactions should count in Jan");

        let feb_stats = calculate_month_stats(&transactions, "2025-02", &[], &budgets, &[], None);
        assert_eq!(feb_stats.total_inflow, dec!(5000), "Salary should count in Feb stats");
        assert_eq!(feb_stats.transaction_count, 2, "Both salary and expense should count in Feb");
    }

    #[test]
    fn test_calculate_category_sums_sorting() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-16", "Transport", dec!(-50)),
            tx("Checking", "2025-01-17", "Entertainment", dec!(-200)),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[], &[]);

        assert_eq!(sums[0].category, "Entertainment");
        assert_eq!(sums[1].category, "Food");
        assert_eq!(sums[2].category, "Transport");
    }

    #[test]
    fn test_budget_view_initialization() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-02-15", "Food", dec!(-30)),
        ];

        let budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        assert!(budget.months.contains(&"2025-01".to_string()));
        assert!(budget.months.contains(&"2025-02".to_string()));
        assert!(budget.months.len() > 2);
        assert_eq!(budget.selected_month(), &budget.current_month);
        assert_eq!(budget.items.len(), 1);
    }

    #[test]
    fn test_budget_view_month_navigation() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-02-15", "Food", dec!(-30)),
            tx("Checking", "2025-03-15", "Food", dec!(-20)),
        ];

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let start_idx = budget.selected_month_idx;
        let start_month = budget.selected_month().to_string();

        budget.next_month(&transactions, &[]);
        assert_eq!(budget.selected_month_idx, start_idx + 1);

        budget.previous_month(&transactions, &[]);
        assert_eq!(budget.selected_month(), start_month);

        budget.previous_month(&transactions, &[]);
        if start_idx > 0 {
            assert_eq!(budget.selected_month_idx, start_idx - 1);
        }
    }

    #[test]
    fn test_go_to_current_month() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-02-15", "Food", dec!(-30)),
        ];

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        let current_month_idx = budget.months.iter().position(|m| m == &budget.current_month).unwrap();

        budget.next_month(&transactions, &[]);
        budget.next_month(&transactions, &[]);
        assert_ne!(budget.selected_month_idx, current_month_idx);

        budget.go_to_current_month(&transactions, &[]);
        assert_eq!(budget.selected_month_idx, current_month_idx);
        assert_eq!(budget.selected_month(), budget.current_month);
    }

    #[test]
    fn test_go_to_month() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-02-15", "Food", dec!(-30)),
            tx("Checking", "2025-03-15", "Food", dec!(-40)),
        ];

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        let jan_idx = budget.months.iter().position(|m| m == "2025-01").unwrap();

        budget.go_to_month("2025-01", &transactions, &[]);
        assert_eq!(budget.selected_month_idx, jan_idx);
        assert_eq!(budget.selected_month(), "2025-01");
    }

    #[test]
    fn test_go_to_month_nonexistent() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
        ];

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        let original_idx = budget.selected_month_idx;

        budget.go_to_month("1999-01", &transactions, &[]);
        assert_eq!(budget.selected_month_idx, original_idx);
    }

    #[test]
    fn test_ensure_selected_visible_scrolls_left() {
        let mut budget = BudgetView::new(&[], &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        budget.month_scroll_offset = 5;
        budget.selected_month_idx = 2;
        budget.ensure_selected_visible(8);
        assert_eq!(budget.month_scroll_offset, 2);
    }

    #[test]
    fn test_ensure_selected_visible_scrolls_right() {
        let mut budget = BudgetView::new(&[], &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        budget.month_scroll_offset = 0;
        budget.selected_month_idx = 10;
        budget.ensure_selected_visible(8);
        assert_eq!(budget.month_scroll_offset, 3);
    }

    #[test]
    fn test_ensure_selected_visible_no_scroll_needed() {
        let mut budget = BudgetView::new(&[], &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        budget.month_scroll_offset = 2;
        budget.selected_month_idx = 5;
        budget.ensure_selected_visible(8);
        assert_eq!(budget.month_scroll_offset, 2);
    }

    #[test]
    fn test_ensure_selected_visible_zero_max() {
        let mut budget = BudgetView::new(&[], &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        budget.month_scroll_offset = 5;
        budget.selected_month_idx = 2;
        budget.ensure_selected_visible(0);
        assert_eq!(budget.month_scroll_offset, 5);
    }

    #[test]
    fn test_budget_view_category_navigation() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-01-16", "Transport", dec!(-30)),
            tx("Checking", "2025-01-17", "Entertainment", dec!(-20)),
        ];

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        assert_eq!(budget.table_state.selected(), Some(0));

        budget.next();
        assert_eq!(budget.table_state.selected(), Some(1));

        budget.next();
        assert_eq!(budget.table_state.selected(), Some(2));

        budget.next();
        assert_eq!(budget.table_state.selected(), Some(2));

        budget.previous();
        assert_eq!(budget.table_state.selected(), Some(1));

        budget.previous();
        assert_eq!(budget.table_state.selected(), Some(0));

        budget.previous();
        assert_eq!(budget.table_state.selected(), Some(0));
    }

    #[test]
    fn test_budget_view_page_down() {
        let transactions: Vec<Transaction> = (0..20)
            .map(|i| tx("Checking", "2025-01-15", &format!("Cat{}", i), dec!(-10)))
            .collect();

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        assert_eq!(budget.table_state.selected(), Some(0));

        budget.page_down(5);
        assert_eq!(budget.table_state.selected(), Some(5));

        budget.page_down(5);
        assert_eq!(budget.table_state.selected(), Some(10));

        budget.page_down(15);
        assert_eq!(budget.table_state.selected(), Some(19));
    }

    #[test]
    fn test_budget_view_page_up() {
        let transactions: Vec<Transaction> = (0..20)
            .map(|i| tx("Checking", "2025-01-15", &format!("Cat{}", i), dec!(-10)))
            .collect();

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        budget.table_state.select(Some(15));

        budget.page_up(5);
        assert_eq!(budget.table_state.selected(), Some(10));

        budget.page_up(15);
        assert_eq!(budget.table_state.selected(), Some(0));
    }

    #[test]
    fn test_budget_view_page_navigation_empty() {
        let mut budget = BudgetView::new(&[], &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        budget.page_down(5);
        assert_eq!(budget.table_state.selected(), None);

        budget.page_up(5);
        assert_eq!(budget.table_state.selected(), None);
    }

    #[test]
    fn test_budget_view_empty_transactions() {
        let budget = BudgetView::new(&[], &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        assert!(budget.months.len() >= 12);
        assert!(budget.months.contains(&budget.current_month));
        assert_eq!(budget.selected_month(), &budget.current_month);
        assert_eq!(budget.items.len(), 0);
        assert_eq!(budget.table_state.selected(), None);
    }

    #[test]
    fn test_calculate_category_sums_shows_all_categories() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-02-15", "Transport", dec!(-30)),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[], &[]);

        assert_eq!(sums.len(), 2);
        let food = sums.iter().find(|s| s.category == "Food").unwrap();
        assert_eq!(food.outflow, dec!(50));
        let transport = sums.iter().find(|s| s.category == "Transport").unwrap();
        assert_eq!(transport.outflow, Decimal::ZERO);
        assert_eq!(transport.inflow, Decimal::ZERO);
    }

    #[test]
    fn test_calculate_category_sums_respects_custom_order() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-16", "Transport", dec!(-50)),
            tx("Checking", "2025-01-17", "Entertainment", dec!(-200)),
        ];

        let order = vec!["Transport".to_string(), "Food".to_string()];
        let sums = calculate_category_sums(&transactions, "2025-01", &[], &order);

        assert_eq!(sums[0].category, "Transport");
        assert_eq!(sums[1].category, "Food");
        assert_eq!(sums[2].category, "Entertainment");
    }

    #[test]
    fn test_months_between_same_month() {
        assert_eq!(months_between("2025-01", "2025-01"), 0);
    }

    #[test]
    fn test_months_between_future() {
        assert_eq!(months_between("2025-01", "2025-06"), 5);
        assert_eq!(months_between("2025-01", "2026-01"), 12);
        assert_eq!(months_between("2025-06", "2026-03"), 9);
    }

    #[test]
    fn test_months_between_past() {
        assert_eq!(months_between("2025-06", "2025-01"), -5);
    }

    #[test]
    fn test_months_between_invalid() {
        assert_eq!(months_between("invalid", "2025-01"), 0);
        assert_eq!(months_between("2025-01", "invalid"), 0);
    }

    #[test]
    fn test_increment_month() {
        assert_eq!(increment_month(2025, 1), (2025, 2));
        assert_eq!(increment_month(2025, 11), (2025, 12));
        assert_eq!(increment_month(2025, 12), (2026, 1));
    }

    #[test]
    fn test_generate_future_months() {
        let future = generate_future_months("2025-01", 3);
        assert_eq!(future, vec!["2025-02", "2025-03", "2025-04"]);
    }

    #[test]
    fn test_generate_future_months_year_rollover() {
        let future = generate_future_months("2025-11", 3);
        assert_eq!(future, vec!["2025-12", "2026-01", "2026-02"]);
    }

    #[test]
    fn test_generate_future_months_zero_count() {
        let future = generate_future_months("2025-01", 0);
        assert!(future.is_empty());
    }

    #[test]
    fn test_generate_future_months_invalid_input() {
        assert!(generate_future_months("", 3).is_empty());
        assert!(generate_future_months("invalid", 3).is_empty());
        assert!(generate_future_months("2025", 3).is_empty());
    }

    #[test]
    fn test_parse_month() {
        assert_eq!(parse_month("2025-01"), Some((2025, 1)));
        assert_eq!(parse_month("2025-12"), Some((2025, 12)));
        assert_eq!(parse_month(""), None);
        assert_eq!(parse_month("invalid"), None);
        assert_eq!(parse_month("2025"), None);
    }

    #[test]
    fn test_is_future_month() {
        assert!(is_future_month("2025-02", "2025-01"));
        assert!(!is_future_month("2025-01", "2025-01"));
        assert!(!is_future_month("2024-12", "2025-01"));
    }

    #[test]
    fn test_calculate_scheduled_due_matches_month() {
        let schedules = vec![
            ScheduledTransaction {
                id: "1".into(),
                description: "Rent".into(),
                category: "Housing".into(),
                amount: dec!(-1000),
                currency: "DKK".into(),
                recurrence: crate::models::Recurrence::Monthly(1),
                next_date: "2025-01-01".into(),
                created_at: "2025-01-01".into(),
            },
            ScheduledTransaction {
                id: "2".into(),
                description: "Insurance".into(),
                category: "Housing".into(),
                amount: dec!(-200),
                currency: "DKK".into(),
                recurrence: crate::models::Recurrence::Monthly(15),
                next_date: "2025-02-15".into(),
                created_at: "2025-01-01".into(),
            },
        ];

        assert_eq!(calculate_scheduled_due(&schedules, "Housing", "2025-01"), dec!(1000));
        assert_eq!(calculate_scheduled_due(&schedules, "Housing", "2025-02"), dec!(200));
        assert_eq!(calculate_scheduled_due(&schedules, "Housing", "2025-03"), dec!(0));
    }

    #[test]
    fn test_calculate_scheduled_due_filters_by_category() {
        let schedules = vec![
            ScheduledTransaction {
                id: "1".into(),
                description: "Rent".into(),
                category: "Housing".into(),
                amount: dec!(-1000),
                currency: "DKK".into(),
                recurrence: crate::models::Recurrence::Monthly(1),
                next_date: "2025-01-01".into(),
                created_at: "2025-01-01".into(),
            },
        ];

        assert_eq!(calculate_scheduled_due(&schedules, "Food", "2025-01"), dec!(0));
    }

    #[test]
    fn test_calculate_scheduled_due_sums_multiple() {
        let schedules = vec![
            ScheduledTransaction {
                id: "1".into(),
                description: "Rent".into(),
                category: "Housing".into(),
                amount: dec!(-1000),
                currency: "DKK".into(),
                recurrence: crate::models::Recurrence::Monthly(1),
                next_date: "2025-01-01".into(),
                created_at: "2025-01-01".into(),
            },
            ScheduledTransaction {
                id: "2".into(),
                description: "Utilities".into(),
                category: "Housing".into(),
                amount: dec!(-200),
                currency: "DKK".into(),
                recurrence: crate::models::Recurrence::Monthly(15),
                next_date: "2025-01-15".into(),
                created_at: "2025-01-01".into(),
            },
        ];

        assert_eq!(calculate_scheduled_due(&schedules, "Housing", "2025-01"), dec!(1200));
    }

    #[test]
    fn test_calculate_scheduled_due_excludes_income() {
        let schedules = vec![
            ScheduledTransaction {
                id: "1".into(),
                description: "Rent".into(),
                category: "Housing".into(),
                amount: dec!(-1000),
                currency: "DKK".into(),
                recurrence: crate::models::Recurrence::Monthly(1),
                next_date: "2025-01-01".into(),
                created_at: "2025-01-01".into(),
            },
            ScheduledTransaction {
                id: "2".into(),
                description: "Salary".into(),
                category: "Income".into(),
                amount: dec!(5000),
                currency: "DKK".into(),
                recurrence: crate::models::Recurrence::Monthly(25),
                next_date: "2025-01-25".into(),
                created_at: "2025-01-01".into(),
            },
        ];

        assert_eq!(calculate_scheduled_due(&schedules, "Housing", "2025-01"), dec!(1000));
        assert_eq!(calculate_scheduled_due(&schedules, "Income", "2025-01"), dec!(0));
    }

    #[test]
    fn test_calculate_scheduled_savings_needed_no_future() {
        let schedules = vec![ScheduledTransaction {
            id: "1".into(),
            description: "Rent".into(),
            category: "Housing".into(),
            amount: dec!(-1000),
            currency: "DKK".into(),
            recurrence: crate::models::Recurrence::Monthly(1),
            next_date: "2025-01-01".into(),
            created_at: "2025-01-01".into(),
        }];

        assert_eq!(
            calculate_scheduled_savings_needed(&schedules, "Housing", "2025-01", dec!(0)),
            dec!(0)
        );
    }

    #[test]
    fn test_calculate_scheduled_savings_needed_one_month_away_excluded() {
        let schedules = vec![ScheduledTransaction {
            id: "1".into(),
            description: "Rent".into(),
            category: "Housing".into(),
            amount: dec!(-1000),
            currency: "DKK".into(),
            recurrence: crate::models::Recurrence::Monthly(1),
            next_date: "2025-02-01".into(),
            created_at: "2025-01-01".into(),
        }];

        assert_eq!(
            calculate_scheduled_savings_needed(&schedules, "Housing", "2025-01", dec!(0)),
            dec!(0)
        );
    }

    #[test]
    fn test_calculate_scheduled_savings_needed_two_months_away_included() {
        let schedules = vec![ScheduledTransaction {
            id: "1".into(),
            description: "Insurance".into(),
            category: "Bills".into(),
            amount: dec!(-600),
            currency: "DKK".into(),
            recurrence: crate::models::Recurrence::Quarterly,
            next_date: "2025-03-01".into(),
            created_at: "2025-01-01".into(),
        }];

        assert_eq!(
            calculate_scheduled_savings_needed(&schedules, "Bills", "2025-01", dec!(0)),
            dec!(300)
        );
    }

    #[test]
    fn test_calculate_scheduled_savings_needed_future() {
        let schedules = vec![ScheduledTransaction {
            id: "1".into(),
            description: "Vacation".into(),
            category: "Travel".into(),
            amount: dec!(-9000),
            currency: "DKK".into(),
            recurrence: crate::models::Recurrence::Once,
            next_date: "2026-06-01".into(),
            created_at: "2025-01-01".into(),
        }];

        // 17 months from 2025-01 to 2026-06, 9000/17 = 529.41
        assert_eq!(
            calculate_scheduled_savings_needed(&schedules, "Travel", "2025-01", dec!(0)),
            dec!(529.41)
        );
    }

    #[test]
    fn test_calculate_scheduled_savings_needed_with_savings() {
        let schedules = vec![ScheduledTransaction {
            id: "1".into(),
            description: "Vacation".into(),
            category: "Travel".into(),
            amount: dec!(-9000),
            currency: "DKK".into(),
            recurrence: crate::models::Recurrence::Once,
            next_date: "2026-06-01".into(),
            created_at: "2025-01-01".into(),
        }];

        // 17 months, (9000-2000)/17 = 411.76
        assert_eq!(
            calculate_scheduled_savings_needed(&schedules, "Travel", "2025-01", dec!(2000)),
            dec!(411.76)
        );
    }

    #[test]
    fn test_calculate_scheduled_savings_needed_excludes_income() {
        let schedules = vec![ScheduledTransaction {
            id: "1".into(),
            description: "Bonus".into(),
            category: "Income".into(),
            amount: dec!(10000),
            currency: "DKK".into(),
            recurrence: crate::models::Recurrence::Once,
            next_date: "2025-12-01".into(),
            created_at: "2025-01-01".into(),
        }];

        assert_eq!(
            calculate_scheduled_savings_needed(&schedules, "Income", "2025-01", dec!(0)),
            dec!(0)
        );
    }

    #[test]
    fn test_calculate_scheduled_savings_needed_already_saved() {
        let schedules = vec![ScheduledTransaction {
            id: "1".into(),
            description: "Vacation".into(),
            category: "Travel".into(),
            amount: dec!(-9000),
            currency: "DKK".into(),
            recurrence: crate::models::Recurrence::Once,
            next_date: "2026-06-01".into(),
            created_at: "2025-01-01".into(),
        }];

        assert_eq!(
            calculate_scheduled_savings_needed(&schedules, "Travel", "2025-01", dec!(10000)),
            dec!(0)
        );
    }

    #[test]
    fn test_calculate_scheduled_savings_needed_picks_nearest() {
        let schedules = vec![
            ScheduledTransaction {
                id: "1".into(),
                description: "Far".into(),
                category: "Travel".into(),
                amount: dec!(-12000),
                currency: "DKK".into(),
                recurrence: crate::models::Recurrence::Once,
                next_date: "2027-01-01".into(),
                created_at: "2025-01-01".into(),
            },
            ScheduledTransaction {
                id: "2".into(),
                description: "Near".into(),
                category: "Travel".into(),
                amount: dec!(-6000),
                currency: "DKK".into(),
                recurrence: crate::models::Recurrence::Once,
                next_date: "2025-07-01".into(),
                created_at: "2025-01-01".into(),
            },
        ];

        // Should pick the nearest (2025-07), 6 months, 6000/6 = 1000
        assert_eq!(
            calculate_scheduled_savings_needed(&schedules, "Travel", "2025-01", dec!(0)),
            dec!(1000)
        );
    }

    #[test]
    fn test_calculate_target_needed_no_target() {
        let targets: Vec<CategoryTarget> = vec![];
        assert_eq!(calculate_target_needed(&targets, "Food", "2025-01"), dec!(0));
    }

    #[test]
    fn test_calculate_target_needed_future_target() {
        let targets = vec![CategoryTarget {
            id: "1".into(),
            category_name: "Savings".into(),
            target_amount: dec!(1200),
            target_date: "2025-12-31".into(),
            saved_amount: dec!(0),
            created_at: "2025-01-01".into(),
        }];

        let needed = calculate_target_needed(&targets, "Savings", "2025-01");
        assert_eq!(needed, dec!(109.09));
    }

    #[test]
    fn test_calculate_target_needed_with_progress() {
        let targets = vec![CategoryTarget {
            id: "1".into(),
            category_name: "Savings".into(),
            target_amount: dec!(1200),
            target_date: "2025-12-31".into(),
            saved_amount: dec!(600),
            created_at: "2025-01-01".into(),
        }];

        let needed = calculate_target_needed(&targets, "Savings", "2025-01");
        assert_eq!(needed, dec!(54.55));
    }

    #[test]
    fn test_calculate_target_needed_already_met() {
        let targets = vec![CategoryTarget {
            id: "1".into(),
            category_name: "Savings".into(),
            target_amount: dec!(1000),
            target_date: "2025-12-31".into(),
            saved_amount: dec!(1000),
            created_at: "2025-01-01".into(),
        }];

        let needed = calculate_target_needed(&targets, "Savings", "2025-01");
        assert_eq!(needed, dec!(0));
    }

    #[test]
    fn test_calculate_target_needed_over_saved() {
        let targets = vec![CategoryTarget {
            id: "1".into(),
            category_name: "Savings".into(),
            target_amount: dec!(1000),
            target_date: "2025-12-31".into(),
            saved_amount: dec!(1500),
            created_at: "2025-01-01".into(),
        }];

        let needed = calculate_target_needed(&targets, "Savings", "2025-01");
        assert_eq!(needed, dec!(0));
    }

    #[test]
    fn test_calculate_target_needed_past_target() {
        let targets = vec![CategoryTarget {
            id: "1".into(),
            category_name: "Savings".into(),
            target_amount: dec!(1000),
            target_date: "2024-12-31".into(),
            saved_amount: dec!(300),
            created_at: "2024-01-01".into(),
        }];

        let needed = calculate_target_needed(&targets, "Savings", "2025-01");
        assert_eq!(needed, dec!(700));
    }

    #[test]
    fn test_update_targets() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
        ];

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        assert!(budget.targets.is_empty());

        let targets = vec![CategoryTarget {
            id: "target-Food".into(),
            category_name: "Food".into(),
            target_amount: dec!(1200),
            target_date: "2025-12".into(),
            saved_amount: dec!(100),
            created_at: "2025-01-01".into(),
        }];

        budget.update_targets(targets.clone(), &transactions, &[]);
        assert_eq!(budget.targets.len(), 1);
        assert_eq!(budget.targets[0].category_name, "Food");
        assert_eq!(budget.targets[0].saved_amount, dec!(100));
    }

    #[test]
    fn test_update_targets_populates_target_needed() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
        ];

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let targets = vec![CategoryTarget {
            id: "target-Food".into(),
            category_name: "Food".into(),
            target_amount: dec!(1100),
            target_date: "2025-12".into(),
            saved_amount: dec!(0),
            created_at: "2025-01-01".into(),
        }];

        budget.update_targets(targets, &transactions, &[]);

        if let Some(BudgetItem::Category(cs)) = budget.items.first() {
            assert!(cs.target_needed > Decimal::ZERO);
        } else {
            panic!("Expected category item");
        }
    }

    #[test]
    fn test_toggle_ignored_adds_category() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let is_ignored = budget.toggle_ignored("Food", &transactions, &[]);

        assert!(is_ignored);
        assert!(budget.ignored_categories.contains(&"Food".to_string()));
    }

    #[test]
    fn test_toggle_ignored_removes_category() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec!["Food".to_string()], vec![], vec![], vec![], vec![], None);

        let is_ignored = budget.toggle_ignored("Food", &transactions, &[]);

        assert!(!is_ignored);
        assert!(!budget.ignored_categories.contains(&"Food".to_string()));
    }


    #[test]
    fn test_toggle_ignored_removes_from_hidden() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let hidden = vec!["Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), hidden, vec![], vec![], vec![], vec![], vec![], None);

        assert!(budget.hidden_categories.contains(&"Food".to_string()));
        
        let is_ignored = budget.toggle_ignored("Food", &transactions, &[]);

        assert!(is_ignored);
        assert!(budget.ignored_categories.contains(&"Food".to_string()));
        assert!(!budget.hidden_categories.contains(&"Food".to_string()));
    }


    #[test]
    fn test_unignore_previously_hidden_stays_normal() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let hidden = vec!["Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), hidden, vec![], vec![], vec![], vec![], vec![], None);

        budget.toggle_ignored("Food", &transactions, &[]);
        assert!(!budget.hidden_categories.contains(&"Food".to_string()));
        assert!(budget.ignored_categories.contains(&"Food".to_string()));
        
        budget.toggle_ignored("Food", &transactions, &[]);
        assert!(!budget.hidden_categories.contains(&"Food".to_string()));
        assert!(!budget.ignored_categories.contains(&"Food".to_string()));
    }

    #[test]
    fn test_ignored_categories_excluded_from_stats() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Salary", dec!(5000)),
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Ignored Income", dec!(1000)),
        ];
        let mut budgets = HashMap::new();
        budgets.insert("Food".to_string(), dec!(200));
        budgets.insert("Ignored Income".to_string(), dec!(500));
        let ignored = vec!["Ignored Income".to_string()];

        let stats = calculate_month_stats(&transactions, "2025-01", &[], &budgets, &ignored, None);

        assert_eq!(stats.total_inflow, dec!(5000), "Ignored inflow should be excluded");
        assert_eq!(stats.total_budgeted, dec!(200), "Ignored budget should be excluded");
        assert_eq!(stats.transaction_count, 2, "Ignored transactions should not count");
    }


    #[test]
    fn test_total_needed_sums_categories() {
        let transactions = vec![
            tx("Checking", "2026-01-15", "Food", dec!(-100)),
            tx("Checking", "2026-01-15", "Transport", dec!(-50)),
        ];

        let targets = vec![
            CategoryTarget {
                id: "target-Food".into(),
                category_name: "Food".into(),
                target_amount: dec!(600),
                target_date: "2026-12".into(),
                saved_amount: dec!(0),
                created_at: "2026-01-01".into(),
            },
            CategoryTarget {
                id: "target-Transport".into(),
                category_name: "Transport".into(),
                target_amount: dec!(300),
                target_date: "2026-12".into(),
                saved_amount: dec!(0),
                created_at: "2026-01-01".into(),
            },
        ];

        let budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], targets, None);

        assert!(budget.stats.total_needed > Decimal::ZERO, "Should have needed sum");
    }

    #[test]
    fn test_total_needed_excludes_ignored() {
        let transactions = vec![
            tx("Checking", "2026-01-15", "Food", dec!(-100)),
            tx("Checking", "2026-01-15", "Ignored", dec!(-50)),
        ];

        let targets = vec![
            CategoryTarget {
                id: "target-Food".into(),
                category_name: "Food".into(),
                target_amount: dec!(600),
                target_date: "2026-12".into(),
                saved_amount: dec!(0),
                created_at: "2026-01-01".into(),
            },
            CategoryTarget {
                id: "target-Ignored".into(),
                category_name: "Ignored".into(),
                target_amount: dec!(300),
                target_date: "2026-12".into(),
                saved_amount: dec!(0),
                created_at: "2026-01-01".into(),
            },
        ];

        let ignored = vec!["Ignored".to_string()];
        let budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], ignored, vec![], vec![], vec![], targets, None);

        let food_needed = budget.items.iter()
            .filter_map(|item| match item {
                BudgetItem::Category(cs) if cs.category == "Food" => Some(cs.needed()),
                _ => None,
            })
            .next()
            .unwrap_or(Decimal::ZERO);

        assert_eq!(budget.stats.total_needed, food_needed, "Ignored category should not be in total");
    }

    #[test]
    fn test_ignored_categories_appear_under_header() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
        ];
        let ignored = vec!["Food".to_string()];
        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &[], &HashMap::new(), &[], &ignored, &[], &[], &[], &rollover_cache, None);

        let header_idx = items.iter().position(|item| matches!(item, BudgetItem::Header(name, _) if name == "Ignored"));
        assert!(header_idx.is_some(), "Should have Ignored header");

        let header_idx = header_idx.unwrap();
        if let Some(BudgetItem::Category(cs)) = items.get(header_idx + 1) {
            assert_eq!(cs.category, "Food", "Food should be under Ignored header");
        } else {
            panic!("Expected Food category after Ignored header");
        }
    }

    #[test]
    fn test_get_category_placement() {
        let hidden = vec!["Hidden".to_string()];
        let ignored = vec!["Ignored".to_string()];

        assert!(matches!(get_category_placement("Normal", &hidden, &ignored), CategoryPlacement::Normal));
        assert!(matches!(get_category_placement("Hidden", &hidden, &ignored), CategoryPlacement::Hidden));
        assert!(matches!(get_category_placement("Ignored", &hidden, &ignored), CategoryPlacement::Ignored));
    }

    #[test]
    fn test_hidden_takes_precedence_over_ignored() {
        let hidden = vec!["Both".to_string()];
        let ignored = vec!["Both".to_string()];

        assert!(matches!(get_category_placement("Both", &hidden, &ignored), CategoryPlacement::Hidden));
    }

    #[test]
    fn test_add_category_inserts_at_selection() {
        let transactions = vec![tx("Checking", "2025-01-01", "Existing", dec!(-100))];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        budget.table_state.select(Some(0));
        budget.add_category("NewCategory".into(), &transactions, &[]);

        assert!(budget.category_order.contains(&"NewCategory".to_string()));
    }

    #[test]
    fn test_add_category_skips_duplicate() {
        let transactions = vec![tx("Checking", "2025-01-01", "Existing", dec!(-100))];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        budget.add_category("Existing".into(), &transactions, &[]);
        let count_before = budget.category_order.iter().filter(|c| *c == "Existing").count();

        budget.add_category("Existing".into(), &transactions, &[]);
        let count_after = budget.category_order.iter().filter(|c| *c == "Existing").count();

        assert_eq!(count_before, count_after);
    }

    #[test]
    fn test_add_header_vs_add_category() {
        let transactions = vec![tx("Checking", "2025-01-01", "Existing", dec!(-100))];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        budget.add_header("MyHeader".into(), &transactions, &[]);
        budget.add_category("MyCategory".into(), &transactions, &[]);

        assert!(budget.category_order.contains(&"=MyHeader".to_string()));
        assert!(budget.category_order.contains(&"MyCategory".to_string()));
    }

    #[test]
    fn test_add_category_without_transactions_appears_in_items() {
        let transactions = vec![tx("Checking", "2025-01-01", "Existing", dec!(-100))];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        budget.add_category("NewEmptyCategory".into(), &transactions, &[]);

        assert!(budget.category_order.contains(&"NewEmptyCategory".to_string()));
        let has_category = budget.items.iter().any(|item| {
            matches!(item, BudgetItem::Category(sum) if sum.category == "NewEmptyCategory")
        });
        assert!(has_category, "New category without transactions should appear in items");
    }

    #[test]
    fn test_category_without_transactions_in_initial_order_appears() {
        let transactions = vec![tx("Checking", "2025-01-01", "Food", dec!(-100))];
        let category_order = vec!["EmptyCategory".to_string(), "Food".to_string()];
        let budget = BudgetView::new(&transactions, &[], category_order, HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let has_empty = budget.items.iter().any(|item| {
            matches!(item, BudgetItem::Category(sum) if sum.category == "EmptyCategory")
        });
        assert!(has_empty, "Category without transactions from initial order should appear");

        let has_food = budget.items.iter().any(|item| {
            matches!(item, BudgetItem::Category(sum) if sum.category == "Food")
        });
        assert!(has_food, "Category with transactions should also appear");
    }

    #[test]
    fn test_auto_generated_headers_not_saved_to_category_order() {
        let transactions = vec![
            tx("Checking", "2025-01-01", "Food", dec!(-100)),
        ];
        let category_order = vec!["=Hidden".to_string(), "=Ignored".to_string(), "Food".to_string()];
        let hidden = vec!["Food".to_string()];
        let budget = BudgetView::new(&transactions, &[], category_order, HashMap::new(), hidden, vec![], vec![], vec![], vec![], vec![], None);

        assert!(!budget.category_order.contains(&"=Hidden".to_string()));
        assert!(!budget.category_order.contains(&"=Ignored".to_string()));

        let hidden_count = budget.items.iter().filter(|i| matches!(i, BudgetItem::Header(n, _) if n == "Hidden")).count();
        let ignored_count = budget.items.iter().filter(|i| matches!(i, BudgetItem::Header(n, _) if n == "Ignored")).count();
        assert_eq!(hidden_count, 1);
        assert_eq!(ignored_count, 0);
    }

    #[test]
    fn test_toggle_fold_adds_header() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let is_folded = budget.toggle_fold("MyHeader", &transactions, &[]);

        assert!(is_folded);
        assert!(budget.folded_headers.contains(&"MyHeader".to_string()));
    }

    #[test]
    fn test_toggle_fold_removes_header() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec!["MyHeader".to_string()], vec![], vec![], None);

        let is_folded = budget.toggle_fold("MyHeader", &transactions, &[]);

        assert!(!is_folded);
        assert!(!budget.folded_headers.contains(&"MyHeader".to_string()));
    }

    #[test]
    fn test_folded_header_hides_categories() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
        ];
        let category_order = vec![
            "=Expenses".to_string(),
            "Food".to_string(),
            "Transport".to_string(),
        ];
        let folded = vec!["Expenses".to_string()];

        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &category_order, &HashMap::new(), &[], &[], &folded, &[], &[], &rollover_cache, None);

        assert!(items.iter().any(|item| matches!(item, BudgetItem::Header(name, _) if name == "Expenses")));
        assert!(!items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")));
        assert!(!items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport")));
    }

    #[test]
    fn test_unfolded_header_shows_categories() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
        ];
        let category_order = vec![
            "=Expenses".to_string(),
            "Food".to_string(),
            "Transport".to_string(),
        ];
        let folded: Vec<String> = vec![];

        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &category_order, &HashMap::new(), &[], &[], &folded, &[], &[], &rollover_cache, None);

        assert!(items.iter().any(|item| matches!(item, BudgetItem::Header(name, _) if name == "Expenses")));
        assert!(items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")));
        assert!(items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport")));
    }

    #[test]
    fn test_delete_header_cleans_up_folded_state() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let category_order = vec!["=Expenses".to_string(), "Food".to_string()];
        let folded = vec!["Expenses".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], category_order, HashMap::new(), vec![], vec![], vec![], folded, vec![], vec![], None);

        budget.table_state.select(Some(0));
        let deleted = budget.delete_header(&transactions, &[]);

        assert_eq!(deleted, Some("Expenses".to_string()));
        assert!(!budget.folded_headers.contains(&"Expenses".to_string()));
    }


    #[test]
    fn test_toggle_fold_updates_items() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
        ];
        let category_order = vec![
            "=Expenses".to_string(),
            "Food".to_string(),
            "Transport".to_string(),
        ];
        let mut budget = BudgetView::new(&transactions, &[], category_order, HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        budget.table_state.select(Some(0));
        
        assert!(budget.items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")));
        assert!(budget.items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport")));
        
        budget.toggle_fold("Expenses", &transactions, &[]);
        
        assert!(!budget.items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")));
        assert!(!budget.items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport")));
        
        budget.toggle_fold("Expenses", &transactions, &[]);
        
        assert!(budget.items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")));
        assert!(budget.items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport")));
    }


    #[test]
    fn test_hidden_header_collapsed_by_default() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let hidden = vec!["Food".to_string()];
        let budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), hidden, vec![], vec![], vec![], vec![], vec![], None);

        assert!(budget.folded_headers.contains(&"Hidden".to_string()));
    }

    #[test]
    fn test_folded_ignored_header_hides_categories() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
        ];
        let ignored = vec!["Food".to_string()];
        let folded = vec!["Ignored".to_string()];
        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &[], &HashMap::new(), &[], &ignored, &folded, &[], &[], &rollover_cache, None);

        assert!(items.iter().any(|item| matches!(item, BudgetItem::Header(name, _) if name == "Ignored")),
            "Ignored header should still be shown");
        assert!(!items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")),
            "Food should be hidden when Ignored header is folded");
        assert!(items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport")),
            "Transport should still be shown");
    }

    #[test]
    fn test_folded_hidden_header_hides_categories() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
        ];
        let hidden = vec!["Food".to_string()];
        let folded = vec!["Hidden".to_string()];
        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &[], &HashMap::new(), &hidden, &[], &folded, &[], &[], &rollover_cache, None);

        assert!(items.iter().any(|item| matches!(item, BudgetItem::Header(name, _) if name == "Hidden")),
            "Hidden header should still be shown");
        assert!(!items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")),
            "Food should be hidden when Hidden header is folded");
        assert!(items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport")),
            "Transport should still be shown");
    }

    #[test]
    fn test_unfolded_ignored_header_shows_categories() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let ignored = vec!["Food".to_string()];
        let folded: Vec<String> = vec![];
        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &[], &HashMap::new(), &[], &ignored, &folded, &[], &[], &rollover_cache, None);

        assert!(items.iter().any(|item| matches!(item, BudgetItem::Header(name, _) if name == "Ignored")));
        assert!(items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")),
            "Food should be shown when Ignored header is not folded");
    }

    #[test]
    fn test_toggle_fold_ignored_header() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let ignored = vec!["Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], ignored, vec![], vec![], vec![], vec![], None);

        assert!(budget.items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")),
            "Food should be visible initially");

        budget.toggle_fold("Ignored", &transactions, &[]);

        assert!(budget.folded_headers.contains(&"Ignored".to_string()));
        assert!(!budget.items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")),
            "Food should be hidden after folding");

        budget.toggle_fold("Ignored", &transactions, &[]);

        assert!(!budget.folded_headers.contains(&"Ignored".to_string()));
        assert!(budget.items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")),
            "Food should be visible after unfolding");
    }

    #[test]
    fn test_categories_not_in_order_respect_fold() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
        ];
        let category_order = vec![
            "=Expenses".to_string(),
        ];
        let folded = vec!["Expenses".to_string()];

        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &category_order, &HashMap::new(), &[], &[], &folded, &[], &[], &rollover_cache, None);

        assert!(items.iter().any(|item| matches!(item, BudgetItem::Header(name, _) if name == "Expenses")));
        assert!(!items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")),
            "Food should be hidden when header is folded");
        assert!(!items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport")),
            "Transport should be hidden when header is folded");
    }


    #[test]
    fn test_categories_without_header_always_show() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
        ];
        let category_order: Vec<String> = vec![];
        let folded: Vec<String> = vec![];

        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &category_order, &HashMap::new(), &[], &[], &folded, &[], &[], &rollover_cache, None);

        assert!(items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Food")));
        assert!(items.iter().any(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport")));
    }

    #[test]
    fn test_balance_is_net_plus_budget() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(50),
            inflow: Decimal::ZERO,
            outflow: dec!(30),
            budget: Some(dec!(100)),
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.balance(), dec!(70));
    }

    #[test]
    fn test_balance_ignores_rollover() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(-20),
            inflow: Decimal::ZERO,
            outflow: dec!(30),
            budget: Some(dec!(100)),
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.balance(), dec!(70));
    }

    #[test]
    fn test_calculate_rollovers_empty_transactions() {
        let transactions: Vec<Transaction> = vec![];
        let all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let result = calculate_rollovers(&transactions, "2025-02", &[], &all_budgets, None, &[]);
        assert!(result.rollovers.is_empty());
        assert_eq!(result.total_overspent, Decimal::ZERO);
    }

    #[test]
    fn test_calculate_rollovers_single_month_no_rollover() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let result = calculate_rollovers(&transactions, "2025-01", &[], &all_budgets, None, &[]);
        assert_eq!(result.rollovers.get("Food"), Some(&Decimal::ZERO));
    }

    #[test]
    fn test_calculate_rollovers_accumulates_across_months() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-02-15", "Food", dec!(-30)),
        ];
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut jan_budgets = HashMap::new();
        jan_budgets.insert("Food".to_string(), dec!(100));
        all_budgets.insert("2025-01".to_string(), jan_budgets);

        let result = calculate_rollovers(&transactions, "2025-02", &[], &all_budgets, None, &[]);
        assert_eq!(result.rollovers.get("Food"), Some(&dec!(50)));

        let result_mar = calculate_rollovers(&transactions, "2025-03", &[], &all_budgets, None, &[]);
        assert_eq!(result_mar.rollovers.get("Food"), Some(&dec!(20)));
    }

    #[test]
    fn test_calculate_rollovers_negative_balance_resets_to_zero() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-150)),
        ];
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut jan_budgets = HashMap::new();
        jan_budgets.insert("Food".to_string(), dec!(100));
        all_budgets.insert("2025-01".to_string(), jan_budgets);

        let result = calculate_rollovers(&transactions, "2025-02", &[], &all_budgets, None, &[]);
        assert_eq!(result.rollovers.get("Food"), Some(&Decimal::ZERO), "Negative rollover should reset to zero");
        assert_eq!(result.total_overspent, dec!(50), "Overspent amount should be tracked");
    }

    #[test]
    fn test_calculate_rollovers_excludes_archived_accounts() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("OldAccount", "2025-01-15", "Food", dec!(-100)),
        ];
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut jan_budgets = HashMap::new();
        jan_budgets.insert("Food".to_string(), dec!(100));
        all_budgets.insert("2025-01".to_string(), jan_budgets);

        let archived = vec!["OldAccount".to_string()];
        let result = calculate_rollovers(&transactions, "2025-02", &archived, &all_budgets, None, &[]);
        assert_eq!(result.rollovers.get("Food"), Some(&dec!(50)));
    }

    #[test]
    fn test_calculate_rollovers_cumulative_overspent() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-150)),
            tx("Checking", "2025-02-15", "Food", dec!(-80)),
        ];
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut jan_budgets = HashMap::new();
        jan_budgets.insert("Food".to_string(), dec!(100));
        all_budgets.insert("2025-01".to_string(), jan_budgets);
        let mut feb_budgets = HashMap::new();
        feb_budgets.insert("Food".to_string(), dec!(50));
        all_budgets.insert("2025-02".to_string(), feb_budgets);

        let result = calculate_rollovers(&transactions, "2025-03", &[], &all_budgets, None, &[]);
        assert_eq!(result.rollovers.get("Food"), Some(&Decimal::ZERO), "Rollover should be zero");
        assert_eq!(result.total_overspent, dec!(80), "Overspent should accumulate: 50 from Jan + 30 from Feb");
    }

    #[test]
    fn test_calculate_rollovers_mixed_positive_negative() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-150)),
            tx("Checking", "2025-01-15", "Transport", dec!(-30)),
        ];
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut jan_budgets = HashMap::new();
        jan_budgets.insert("Food".to_string(), dec!(100));
        jan_budgets.insert("Transport".to_string(), dec!(100));
        all_budgets.insert("2025-01".to_string(), jan_budgets);

        let result = calculate_rollovers(&transactions, "2025-02", &[], &all_budgets, None, &[]);
        assert_eq!(result.rollovers.get("Food"), Some(&Decimal::ZERO), "Food overspent should reset to zero");
        assert_eq!(result.rollovers.get("Transport"), Some(&dec!(70)), "Transport should have positive rollover");
        assert_eq!(result.total_overspent, dec!(50), "Only Food's overspent should be tracked");
    }

    #[test]
    fn test_month_stats_difference_includes_overspent() {
        let stats = MonthStats {
            total_inflow: dec!(1000),
            total_budgeted: dec!(800),
            total_needed: Decimal::ZERO,
            total_overspent: dec!(150),
            total_rollover: Decimal::ZERO,
            transaction_count: 10,
        };
        assert_eq!(stats.difference(), dec!(50), "difference = inflow - budgeted - overspent = 1000 - 800 - 150");
    }

    #[test]
    fn test_month_stats_difference_zero_overspent() {
        let stats = MonthStats {
            total_inflow: dec!(1000),
            total_budgeted: dec!(800),
            total_needed: Decimal::ZERO,
            total_overspent: Decimal::ZERO,
            total_rollover: Decimal::ZERO,
            transaction_count: 10,
        };
        assert_eq!(stats.difference(), dec!(200), "difference = inflow - budgeted when no overspent");
    }

    #[test]
    fn test_calculate_monthly_totals_filters_by_budget_start_date() {
        let transactions = vec![
            tx("Checking", "2024-12-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-01-20", "Food", dec!(-30)),
        ];
        let totals = calculate_monthly_totals(&transactions, "2025-01", &[], Some("2025-01-01"));
        let food_totals = totals.get("Food").unwrap();
        assert_eq!(food_totals.inflow, Decimal::ZERO);
        assert_eq!(food_totals.outflow, dec!(80));
    }

    #[test]
    fn test_calculate_monthly_totals_includes_all_without_start_date() {
        let transactions = vec![
            tx("Checking", "2024-12-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
        ];
        let totals_dec = calculate_monthly_totals(&transactions, "2024-12", &[], None);
        let food_dec = totals_dec.get("Food").unwrap();
        assert_eq!(food_dec.outflow, dec!(100));

        let totals_jan = calculate_monthly_totals(&transactions, "2025-01", &[], None);
        let food_jan = totals_jan.get("Food").unwrap();
        assert_eq!(food_jan.outflow, dec!(50));
    }

    #[test]
    fn test_all_cleared_true_when_all_transactions_cleared() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .category("Food")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-16")
                .category("Food")
                .amount(dec!(-30))
                .cleared(true)
                .build(),
        ];
        let totals = calculate_monthly_totals(&transactions, "2025-01", &[], None);
        let food = totals.get("Food").unwrap();
        assert!(food.all_cleared);
        assert!(food.has_transactions);
    }

    #[test]
    fn test_all_cleared_false_when_some_uncleared() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .category("Food")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-16")
                .category("Food")
                .amount(dec!(-30))
                .cleared(false)
                .build(),
        ];
        let totals = calculate_monthly_totals(&transactions, "2025-01", &[], None);
        let food = totals.get("Food").unwrap();
        assert!(!food.all_cleared);
    }

    #[test]
    fn test_all_cleared_true_when_no_transactions_in_month() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .category("Food")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
        ];
        let totals = calculate_monthly_totals(&transactions, "2025-02", &[], None);
        let food = totals.get("Food").unwrap();
        assert!(!food.has_transactions);
        assert!(food.all_cleared);
    }

    #[test]
    fn test_reconciled_counts_as_cleared() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .category("Food")
                .amount(dec!(-50))
                .reconciled(true)
                .build(),
        ];
        let totals = calculate_monthly_totals(&transactions, "2025-01", &[], None);
        let food = totals.get("Food").unwrap();
        assert!(food.all_cleared);
    }

    #[test]
    fn test_cleared_months_all_cleared() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .category("Food")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-20")
                .category("Transport")
                .amount(dec!(-30))
                .reconciled(true)
                .build(),
        ];
        let months = vec!["2025-01".to_string()];
        let cleared = calculate_cleared_months(&transactions, &months, &[], None);
        assert!(cleared.contains("2025-01"));
    }

    #[test]
    fn test_cleared_months_some_uncleared() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .category("Food")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-20")
                .category("Transport")
                .amount(dec!(-30))
                .build(),
        ];
        let months = vec!["2025-01".to_string()];
        let cleared = calculate_cleared_months(&transactions, &months, &[], None);
        assert!(!cleared.contains("2025-01"));
    }

    #[test]
    fn test_cleared_months_empty_month_not_cleared() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .category("Food")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
        ];
        let months = vec!["2025-01".to_string(), "2025-02".to_string()];
        let cleared = calculate_cleared_months(&transactions, &months, &[], None);
        assert!(cleared.contains("2025-01"));
        assert!(!cleared.contains("2025-02"));
    }

    #[test]
    fn test_cleared_months_excludes_archived_accounts() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .category("Food")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
            TestTransaction::new()
                .account("Archived")
                .date("2025-01-20")
                .category("Transport")
                .amount(dec!(-30))
                .build(),
        ];
        let months = vec!["2025-01".to_string()];
        let archived = vec!["Archived".to_string()];
        let cleared = calculate_cleared_months(&transactions, &months, &archived, None);
        assert!(cleared.contains("2025-01"));
    }

    #[test]
    fn test_calculate_rollovers_filters_by_budget_start_date() {
        let transactions = vec![
            tx("Checking", "2024-11-15", "Food", dec!(-200)),
            tx("Checking", "2024-12-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
        ];
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut dec_budgets = HashMap::new();
        dec_budgets.insert("Food".to_string(), dec!(150));
        all_budgets.insert("2024-12".to_string(), dec_budgets);
        let mut jan_budgets = HashMap::new();
        jan_budgets.insert("Food".to_string(), dec!(100));
        all_budgets.insert("2025-01".to_string(), jan_budgets);

        let result = calculate_rollovers(&transactions, "2025-02", &[], &all_budgets, Some("2024-12-01"), &[]);
        assert_eq!(result.rollovers.get("Food"), Some(&dec!(100)));
    }

    #[test]
    fn test_calculate_rollovers_excludes_early_months_with_start_date() {
        let transactions = vec![
            tx("Checking", "2024-06-15", "Food", dec!(-1000)),
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
        ];
        let all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();

        let result_with_filter = calculate_rollovers(&transactions, "2025-02", &[], &all_budgets, Some("2025-01-01"), &[]);
        assert_eq!(result_with_filter.rollovers.get("Food"), Some(&Decimal::ZERO), "Negative rollover should reset to zero");
        assert_eq!(result_with_filter.total_overspent, dec!(50), "Overspent should track the 50 overage");

        let result_no_filter = calculate_rollovers(&transactions, "2025-02", &[], &all_budgets, None, &[]);
        assert_eq!(result_no_filter.rollovers.get("Food"), Some(&Decimal::ZERO), "Negative rollover should reset to zero");
        assert_eq!(result_no_filter.total_overspent, dec!(1050), "Overspent should accumulate from both months");
    }

    #[test]
    fn test_bulk_budget_assigned_last_month() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-02-15", "Food", dec!(-50)),
        ];
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut jan_budgets = HashMap::new();
        jan_budgets.insert("Food".to_string(), dec!(200));
        jan_budgets.insert("Transport".to_string(), dec!(100));
        all_budgets.insert("2025-01".to_string(), jan_budgets);

        let budget = BudgetView::new(
            &transactions,
            &[],
            vec![],
            all_budgets,
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        let mut budget_feb = budget;
        budget_feb.go_to_month("2025-02", &transactions, &[]);

        let assignments = budget_feb.get_bulk_budget_assignments(BulkBudgetOption::AssignedLastMonth);
        assert_eq!(assignments.len(), 2);
        assert!(assignments.iter().any(|(cat, amt)| cat == "Food" && *amt == dec!(200)));
        assert!(assignments.iter().any(|(cat, amt)| cat == "Transport" && *amt == dec!(100)));
    }

    #[test]
    fn test_bulk_budget_assigned_last_month_first_month_returns_empty() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();

        let mut budget = BudgetView::new(
            &transactions,
            &[],
            vec![],
            all_budgets,
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );
        budget.selected_month_idx = 0;

        let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::AssignedLastMonth);
        assert!(assignments.is_empty());
    }

    #[test]
    fn test_bulk_budget_average_assigned() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();

        let mut jan_budgets = HashMap::new();
        jan_budgets.insert("Food".to_string(), dec!(100));
        all_budgets.insert("2025-01".to_string(), jan_budgets);

        let mut feb_budgets = HashMap::new();
        feb_budgets.insert("Food".to_string(), dec!(200));
        all_budgets.insert("2025-02".to_string(), feb_budgets);

        let mut mar_budgets = HashMap::new();
        mar_budgets.insert("Food".to_string(), dec!(300));
        all_budgets.insert("2025-03".to_string(), mar_budgets);

        let budget = BudgetView::new(
            &transactions,
            &[],
            vec![],
            all_budgets,
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::AverageAssigned);
        assert_eq!(assignments.len(), 1);
        let (cat, avg) = &assignments[0];
        assert_eq!(cat, "Food");
        assert_eq!(*avg, dec!(200));
    }

    #[test]
    fn test_bulk_budget_average_assigned_empty() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();

        let budget = BudgetView::new(
            &transactions,
            &[],
            vec![],
            all_budgets,
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::AverageAssigned);
        assert!(assignments.is_empty());
    }

    #[test]
    fn test_bulk_budget_needed() {
        use crate::models::Recurrence;

        let cur_month = current_month();
        let transactions = vec![
            tx("Checking", &format!("{}-15", cur_month), "Food", dec!(-100)),
        ];
        let all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();

        let schedule = ScheduledTransaction {
            id: "s1".to_string(),
            description: "Groceries".to_string(),
            category: "Food".to_string(),
            amount: dec!(-500),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Monthly(20),
            next_date: format!("{}-20", cur_month),
            created_at: format!("{}-01", cur_month),
        };

        let budget = BudgetView::new(
            &transactions,
            &[],
            vec![],
            all_budgets,
            vec![],
            vec![],
            vec![],
            vec![],
            vec![schedule],
            vec![],
            None,
        );

        let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::Needed);
        assert!(!assignments.is_empty());
        let food_assignment = assignments.iter().find(|(cat, _)| cat == "Food");
        assert!(food_assignment.is_some());
        let (_, amount) = food_assignment.unwrap();
        assert!(*amount > Decimal::ZERO);
    }

    #[test]
    fn test_bulk_budget_needed_excludes_zero() {
        let cur_month = current_month();
        let transactions = vec![
            tx("Checking", &format!("{}-15", cur_month), "Food", dec!(100)),
        ];
        let all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();

        let budget = BudgetView::new(
            &transactions,
            &[],
            vec![],
            all_budgets,
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::Needed);
        let food_assignment = assignments.iter().find(|(cat, _)| cat == "Food");
        assert!(food_assignment.is_none(), "Categories with zero needed should be excluded");
    }

    #[test]
    fn test_bulk_budget_net() {
        let cur_month = current_month();
        let transactions = vec![
            tx("Checking", &format!("{}-15", cur_month), "Food", dec!(-100)),
            tx("Checking", &format!("{}-15", cur_month), "Income", dec!(500)),
        ];
        let budget = BudgetView::new(
            &transactions,
            &[],
            vec![],
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::Net);
        assert_eq!(assignments.len(), 2);
        let food_assignment = assignments.iter().find(|(cat, _)| cat == "Food");
        assert!(food_assignment.is_some());
        assert_eq!(food_assignment.unwrap().1, dec!(100));
        let income_assignment = assignments.iter().find(|(cat, _)| cat == "Income");
        assert!(income_assignment.is_some());
        assert_eq!(income_assignment.unwrap().1, dec!(-500));
    }

    #[test]
    fn test_bulk_budget_net_excludes_zero() {
        let cur_month = current_month();
        let transactions = vec![
            tx("Checking", &format!("{}-15", cur_month), "Food", dec!(-100)),
            tx("Checking", &format!("{}-16", cur_month), "Food", dec!(100)),
        ];
        let budget = BudgetView::new(
            &transactions,
            &[],
            vec![],
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::Net);
        let food_assignment = assignments.iter().find(|(cat, _)| cat == "Food");
        assert!(food_assignment.is_none(), "Categories with zero net should be excluded");
    }

    #[test]
    fn test_rename_category_updates_category_order() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let category_order = vec!["Food".to_string(), "Transport".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], category_order, HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        budget.rename_category("Food", "Groceries");

        assert!(budget.category_order.contains(&"Groceries".to_string()));
        assert!(!budget.category_order.contains(&"Food".to_string()));
    }

    #[test]
    fn test_rename_category_updates_hidden_categories() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let hidden = vec!["Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), hidden, vec![], vec![], vec![], vec![], vec![], None);

        budget.rename_category("Food", "Groceries");

        assert!(budget.hidden_categories.contains(&"Groceries".to_string()));
        assert!(!budget.hidden_categories.contains(&"Food".to_string()));
    }

    #[test]
    fn test_rename_category_updates_ignored_categories() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let ignored = vec!["Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], ignored, vec![], vec![], vec![], vec![], None);

        budget.rename_category("Food", "Groceries");

        assert!(budget.ignored_categories.contains(&"Groceries".to_string()));
        assert!(!budget.ignored_categories.contains(&"Food".to_string()));
    }

    #[test]
    fn test_rename_category_updates_budgets() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let mut all_budgets = HashMap::new();
        let mut month_budgets = HashMap::new();
        month_budgets.insert("Food".to_string(), dec!(500));
        all_budgets.insert("2025-01".to_string(), month_budgets);
        let mut budget = BudgetView::new(&transactions, &[], vec![], all_budgets, vec![], vec![], vec![], vec![], vec![], vec![], None);

        budget.rename_category("Food", "Groceries");

        let jan_budgets = budget.all_budgets.get("2025-01").unwrap();
        assert!(jan_budgets.contains_key("Groceries"));
        assert!(!jan_budgets.contains_key("Food"));
        assert_eq!(jan_budgets.get("Groceries"), Some(&dec!(500)));
    }

    #[test]
    fn test_rename_header_updates_category_order() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let category_order = vec!["=Bills".to_string(), "Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], category_order, HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        budget.rename_header("Bills", "Monthly Bills");

        assert!(budget.category_order.contains(&"=Monthly Bills".to_string()));
        assert!(!budget.category_order.contains(&"=Bills".to_string()));
    }

    #[test]
    fn test_rename_header_updates_folded_headers() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let category_order = vec!["=Bills".to_string(), "Food".to_string()];
        let folded = vec!["Bills".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], category_order, HashMap::new(), vec![], vec![], vec![], folded, vec![], vec![], None);

        budget.rename_header("Bills", "Monthly Bills");

        assert!(budget.folded_headers.contains(&"Monthly Bills".to_string()));
        assert!(!budget.folded_headers.contains(&"Bills".to_string()));
    }

    #[test]
    fn test_rename_header_updates_items() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let category_order = vec!["=Bills".to_string(), "Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], category_order, HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        budget.rename_header("Bills", "Monthly Bills");

        let has_new_header = budget.items.iter().any(|item| {
            matches!(item, BudgetItem::Header(name, _) if name == "Monthly Bills")
        });
        let has_old_header = budget.items.iter().any(|item| {
            matches!(item, BudgetItem::Header(name, _) if name == "Bills")
        });
        assert!(has_new_header);
        assert!(!has_old_header);
    }

    #[test]
    fn test_aggregate_category_sums_empty() {
        let sums: Vec<&CategorySum> = vec![];
        let result = aggregate_category_sums(&sums);
        assert_eq!(result.rollover, Decimal::ZERO);
        assert_eq!(result.inflow, Decimal::ZERO);
        assert_eq!(result.outflow, Decimal::ZERO);
        assert_eq!(result.budget, None);
        assert!(result.all_cleared);
    }

    #[test]
    fn test_aggregate_category_sums_single() {
        let sum = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(100),
            inflow: dec!(50),
            outflow: dec!(30),
            budget: Some(dec!(200)),
            scheduled_due: dec!(10),
            scheduled_savings_needed: dec!(20),
            target_needed: dec!(30),
            all_cleared: true,
        };
        let sums = vec![&sum];
        let result = aggregate_category_sums(&sums);
        assert_eq!(result.rollover, dec!(100));
        assert_eq!(result.inflow, dec!(50));
        assert_eq!(result.outflow, dec!(30));
        assert_eq!(result.budget, Some(dec!(200)));
        assert_eq!(result.scheduled_due, dec!(10));
        assert!(result.all_cleared);
    }

    #[test]
    fn test_aggregate_category_sums_multiple() {
        let sum1 = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(100),
            inflow: dec!(50),
            outflow: dec!(30),
            budget: Some(dec!(200)),
            scheduled_due: dec!(10),
            scheduled_savings_needed: dec!(20),
            target_needed: dec!(30),
            all_cleared: true,
        };
        let sum2 = CategorySum {
            category: "Transport".to_string(),
            rollover: dec!(50),
            inflow: dec!(25),
            outflow: dec!(15),
            budget: Some(dec!(100)),
            scheduled_due: dec!(5),
            scheduled_savings_needed: dec!(10),
            target_needed: dec!(15),
            all_cleared: false,
        };
        let sums = vec![&sum1, &sum2];
        let result = aggregate_category_sums(&sums);
        assert_eq!(result.rollover, dec!(150));
        assert_eq!(result.inflow, dec!(75));
        assert_eq!(result.outflow, dec!(45));
        assert_eq!(result.budget, Some(dec!(300)));
        assert_eq!(result.scheduled_due, dec!(15));
        assert!(!result.all_cleared);
    }

    #[test]
    fn test_aggregate_category_sums_budget_none_when_all_none() {
        let sum1 = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(100),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: true,
        };
        let sum2 = CategorySum {
            category: "Transport".to_string(),
            rollover: dec!(50),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: true,
        };
        let sums = vec![&sum1, &sum2];
        let result = aggregate_category_sums(&sums);
        assert_eq!(result.budget, None);
    }

    #[test]
    fn test_aggregate_category_sums_budget_sums_when_some_none() {
        let sum1 = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: Some(dec!(100)),
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: true,
        };
        let sum2 = CategorySum {
            category: "Transport".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: true,
        };
        let sums = vec![&sum1, &sum2];
        let result = aggregate_category_sums(&sums);
        assert_eq!(result.budget, Some(dec!(100)));
    }

    #[test]
    fn test_folded_header_has_aggregate_sums() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
        ];
        let category_order = vec![
            "=Expenses".to_string(),
            "Food".to_string(),
            "Transport".to_string(),
        ];
        let folded = vec!["Expenses".to_string()];

        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &category_order, &HashMap::new(), &[], &[], &folded, &[], &[], &rollover_cache, None);

        let header = items.iter().find(|item| matches!(item, BudgetItem::Header(name, _) if name == "Expenses"));
        assert!(header.is_some());

        if let Some(BudgetItem::Header(_, Some(agg))) = header {
            assert_eq!(agg.outflow, dec!(150));
            assert_eq!(agg.net(), dec!(-150));
        } else {
            panic!("Expected folded header to have aggregate");
        }
    }

    #[test]
    fn test_unfolded_header_has_no_aggregate() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let category_order = vec![
            "=Expenses".to_string(),
            "Food".to_string(),
        ];
        let folded: Vec<String> = vec![];

        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &category_order, &HashMap::new(), &[], &[], &folded, &[], &[], &rollover_cache, None);

        let header = items.iter().find(|item| matches!(item, BudgetItem::Header(name, _) if name == "Expenses"));
        assert!(header.is_some());

        if let Some(BudgetItem::Header(_, aggregate)) = header {
            assert!(aggregate.is_none(), "Unfolded header should not have aggregate");
        }
    }

    #[test]
    fn test_folded_header_excludes_ignored_categories_from_aggregate() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
            tx("Checking", "2025-01-15", "Subscriptions", dec!(-200)),
        ];
        let category_order = vec![
            "=Expenses".to_string(),
            "Food".to_string(),
            "Transport".to_string(),
            "Subscriptions".to_string(),
        ];
        let ignored = vec!["Subscriptions".to_string()];
        let folded = vec!["Expenses".to_string()];

        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &category_order, &HashMap::new(), &[], &ignored, &folded, &[], &[], &rollover_cache, None);

        let header = items.iter().find(|item| matches!(item, BudgetItem::Header(name, _) if name == "Expenses"));
        assert!(header.is_some());

        if let Some(BudgetItem::Header(_, Some(agg))) = header {
            assert_eq!(agg.outflow, dec!(150), "Aggregate should exclude ignored Subscriptions (-200)");
        } else {
            panic!("Expected folded header to have aggregate");
        }
    }

    #[test]
    fn test_folded_ignored_header_has_aggregate() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Subscriptions", dec!(-200)),
        ];
        let ignored = vec!["Food".to_string(), "Subscriptions".to_string()];
        let folded = vec!["Ignored".to_string()];

        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &[], &HashMap::new(), &[], &ignored, &folded, &[], &[], &rollover_cache, None);

        let header = items.iter().find(|item| matches!(item, BudgetItem::Header(name, _) if name == "Ignored"));
        assert!(header.is_some(), "Ignored header should exist");

        if let Some(BudgetItem::Header(_, Some(agg))) = header {
            assert_eq!(agg.outflow, dec!(300), "Aggregate should include all ignored categories");
        } else {
            panic!("Expected folded Ignored header to have aggregate");
        }
    }

    #[test]
    fn test_folded_hidden_header_has_aggregate() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Internal", dec!(-50)),
        ];
        let hidden = vec!["Food".to_string(), "Internal".to_string()];
        let folded = vec!["Hidden".to_string()];

        let rollover_cache = build_rollover_cache(&transactions, &[], &HashMap::new(), None, &[]);
        let (items, _) = build_budget_items(&transactions, "2025-01", &[], &[], &HashMap::new(), &hidden, &[], &folded, &[], &[], &rollover_cache, None);

        let header = items.iter().find(|item| matches!(item, BudgetItem::Header(name, _) if name == "Hidden"));
        assert!(header.is_some(), "Hidden header should exist");

        if let Some(BudgetItem::Header(_, Some(agg))) = header {
            assert_eq!(agg.outflow, dec!(150), "Aggregate should include all hidden categories");
        } else {
            panic!("Expected folded Hidden header to have aggregate");
        }
    }

    #[test]
    fn test_select_month_by_index() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-02-15", "Food", dec!(-100)),
        ];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let jan_idx = budget.months.iter().position(|m| m == "2025-01").unwrap();
        budget.select_month_by_index(jan_idx, &transactions, &[]);

        assert_eq!(budget.selected_month_idx, jan_idx);
        assert_eq!(budget.selected_month(), "2025-01");
    }

    #[test]
    fn test_select_month_by_index_out_of_bounds() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        let original_idx = budget.selected_month_idx;

        budget.select_month_by_index(9999, &transactions, &[]);

        assert_eq!(budget.selected_month_idx, original_idx);
    }

    #[test]
    fn test_handle_mouse_click_month_tab() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        budget.month_scroll_offset = 0;

        let area = Rect::new(0, 0, 100, 30);
        let month_row = area.y + 1;
        let first_month_col = area.x + 1 + 3 + 1;

        let action = budget.handle_mouse_click(first_month_col, month_row, area);

        assert!(matches!(action, Some(BudgetClickAction::SelectMonth(0))));
    }

    #[test]
    fn test_handle_mouse_click_month_tab_with_offset() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        budget.month_scroll_offset = 2;

        let area = Rect::new(0, 0, 100, 30);
        let month_row = area.y + 1;
        let first_month_col = area.x + 1 + 3 + 1;

        let action = budget.handle_mouse_click(first_month_col, month_row, area);

        assert!(matches!(action, Some(BudgetClickAction::SelectMonth(2))));
    }

    #[test]
    fn test_handle_mouse_click_fold_arrow() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let category_order = vec!["=MyHeader".to_string(), "Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], category_order, HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);
        budget.table_state.select(Some(0));

        let area = Rect::new(0, 0, 100, 30);
        let header_row = area.y + 6;
        let arrow_col = area.x + 1;

        let action = budget.handle_mouse_click(arrow_col, header_row, area);

        assert!(matches!(action, Some(BudgetClickAction::ToggleFold(ref name)) if name == "MyHeader"));
    }

    #[test]
    fn test_handle_mouse_click_header_not_on_arrow() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let category_order = vec!["=MyHeader".to_string(), "Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], category_order, HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let area = Rect::new(0, 0, 100, 30);
        let header_row = area.y + 6;
        let text_col = area.x + 10;

        let action = budget.handle_mouse_click(text_col, header_row, area);

        assert!(matches!(action, Some(BudgetClickAction::SelectRow)));
    }

    #[test]
    fn test_handle_mouse_click_category_row() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let area = Rect::new(0, 0, 100, 30);
        let category_row = area.y + 6;
        let col = area.x + 10;

        let action = budget.handle_mouse_click(col, category_row, area);

        assert!(matches!(action, Some(BudgetClickAction::SelectRow)));
        assert_eq!(budget.table_state.selected(), Some(0));
    }

    #[test]
    fn test_handle_mouse_click_outside_content() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let area = Rect::new(0, 0, 100, 30);
        let below_content_row = area.y + 50;

        let action = budget.handle_mouse_click(10, below_content_row, area);

        assert!(action.is_none());
    }

    #[test]
    fn test_handle_mouse_click_stats_row_returns_none() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let area = Rect::new(0, 0, 100, 30);
        let stats_row = area.y + 4;

        let action = budget.handle_mouse_click(10, stats_row, area);

        assert!(action.is_none());
    }

    #[test]
    fn test_toggle_rollover_adds_category() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], vec![], vec![], vec![], vec![], None);

        let is_disabled = budget.toggle_rollover("Food", &transactions, &[]);

        assert!(is_disabled);
        assert!(budget.rollover_disabled_categories.contains(&"Food".to_string()));
    }

    #[test]
    fn test_toggle_rollover_removes_category() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
        ];
        let rollover_disabled = vec!["Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], rollover_disabled, vec![], vec![], vec![], None);

        let is_disabled = budget.toggle_rollover("Food", &transactions, &[]);

        assert!(!is_disabled);
        assert!(!budget.rollover_disabled_categories.contains(&"Food".to_string()));
    }

    #[test]
    fn test_rollover_disabled_zeroes_category_rollover() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-02-15", "Food", dec!(-50)),
        ];
        let mut budgets = HashMap::new();
        let mut jan_budgets = HashMap::new();
        jan_budgets.insert("Food".to_string(), dec!(200));
        budgets.insert("2025-01".to_string(), jan_budgets);

        let result = calculate_rollovers(&transactions, "2025-02", &[], &budgets, None, &["Food".to_string()]);

        assert_eq!(result.rollovers.get("Food"), Some(&Decimal::ZERO));
        assert_eq!(result.total_rollover, dec!(100));
    }

    #[test]
    fn test_total_rollover_accumulates_disabled_balances() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-100)),
            tx("Checking", "2025-01-15", "Transport", dec!(-50)),
            tx("Checking", "2025-02-15", "Food", dec!(-10)),
        ];
        let mut budgets = HashMap::new();
        let mut jan_budgets = HashMap::new();
        jan_budgets.insert("Food".to_string(), dec!(200));
        jan_budgets.insert("Transport".to_string(), dec!(100));
        budgets.insert("2025-01".to_string(), jan_budgets);

        let result = calculate_rollovers(&transactions, "2025-02", &[], &budgets, None, &["Food".to_string(), "Transport".to_string()]);

        assert_eq!(result.total_rollover, dec!(150));
    }

    #[test]
    fn test_available_equals_rollover_plus_inflow() {
        let stats = MonthStats {
            total_inflow: dec!(5000),
            total_budgeted: dec!(1000),
            total_needed: dec!(500),
            total_overspent: dec!(100),
            total_rollover: dec!(200),
            transaction_count: 10,
        };

        assert_eq!(stats.available(), dec!(5200));
    }

    #[test]
    fn test_rename_category_updates_rollover_disabled() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-100))];
        let rollover_disabled = vec!["Food".to_string()];
        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![], vec![], rollover_disabled, vec![], vec![], vec![], None);

        budget.rename_category("Food", "Groceries");

        assert!(budget.rollover_disabled_categories.contains(&"Groceries".to_string()));
        assert!(!budget.rollover_disabled_categories.contains(&"Food".to_string()));
    }
}
