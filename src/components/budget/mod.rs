pub mod calculations;
pub mod rollover;

use std::collections::{HashMap, HashSet};

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Text},
    widgets::{
        Block, Borders, Cell, HighlightSpacing, Padding, Paragraph, Row, Scrollbar,
        ScrollbarOrientation, ScrollbarState, Table, TableState,
    },
};
use rust_decimal::Decimal;
use unicode_width::UnicodeWidthStr;

use crate::action::BulkBudgetOption;
use crate::models::{CategoryTarget, ScheduledTransaction, Transaction};
use crate::navigation::{DEFAULT_VIEWPORT, ListNavigable, adjust_table_offset};
use crate::state::AppState;

pub use calculations::{
    AMOUNT_COLUMN_WIDTH, DEFAULT_VISIBLE_MONTHS, MONTH_TAB_WIDTH, amount_style, build_budget_items,
    calculate_cleared_months, calculate_complete_stats, current_month, extract_month,
    format_amount, generate_future_months, is_auto_generated_header, is_future_month,
    render_category_row, render_header_row,
};
pub use rollover::{RolloverResult, build_rollover_cache};

#[cfg(test)]
pub use calculations::calculate_category_sums;
#[cfg(test)]
pub use rollover::calculate_rollovers;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NeededUrgency {
    None,
    Future,
    Immediate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BalanceUrgency {
    Funded,
    Overfunded,
    Warning,
    Critical,
}

impl BalanceUrgency {
    pub fn style(self) -> Style {
        match self {
            BalanceUrgency::Critical => Style::new().fg(Color::Red),
            BalanceUrgency::Warning => Style::new().fg(Color::Yellow),
            BalanceUrgency::Funded => Style::new().fg(Color::Green),
            BalanceUrgency::Overfunded => Style::new().fg(Color::Blue),
        }
    }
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
        self.rollover + self.net() + self.budget.unwrap_or(Decimal::ZERO)
    }

    pub fn needed(&self) -> Decimal {
        let required = self
            .scheduled_due
            .max(self.scheduled_savings_needed)
            .max(self.target_needed);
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

    pub fn balance_urgency(&self) -> BalanceUrgency {
        let balance = self.balance();
        let needed = self.needed();
        if balance < Decimal::ZERO || balance < self.scheduled_due {
            BalanceUrgency::Critical
        } else if balance > needed || self.budget.map_or(false, |b| b > needed) {
            BalanceUrgency::Overfunded
        } else if balance >= needed || self.budget.map_or(false, |b| b >= needed) {
            BalanceUrgency::Funded
        } else {
            BalanceUrgency::Warning
        }
    }
}

pub fn aggregate_category_sums(sums: &[&CategorySum]) -> CategorySum {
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

pub const HEADER_PREFIX: &str = "=";

pub fn is_header_entry(s: &str) -> bool {
    s.starts_with(HEADER_PREFIX)
}

pub fn header_name(s: &str) -> &str {
    s.strip_prefix(HEADER_PREFIX).unwrap_or(s)
}

pub fn make_header_entry(name: &str) -> String {
    format!("{}{}", HEADER_PREFIX, name)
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
            .filter(|t| {
                budget_start_date
                    .as_ref()
                    .map_or(true, |start| t.date.as_str() >= start.as_str())
            })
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
        let selected_month = months
            .get(selected_month_idx)
            .map(|s| s.as_str())
            .unwrap_or("");
        let rollover_cache = build_rollover_cache(
            transactions,
            archived,
            &all_budgets,
            budget_start_date.as_deref(),
            &rollover_disabled_categories,
        );
        let (items, total_overspent) = build_budget_items(
            transactions,
            selected_month,
            archived,
            &category_order,
            &all_budgets,
            &hidden_categories,
            &ignored_categories,
            &folded_headers,
            &schedules,
            &targets,
            &rollover_cache,
            budget_start_date.as_deref(),
        );

        let mut table_state = TableState::default();
        if !items.is_empty() {
            table_state.select(Some(0));
        }

        let len = items.len();
        let current_budgets = all_budgets.get(selected_month).cloned().unwrap_or_default();
        let total_rollover = rollover_cache
            .get(selected_month)
            .map(|r| r.total_rollover)
            .unwrap_or(Decimal::ZERO);
        let stats = calculate_complete_stats(
            transactions,
            selected_month,
            archived,
            &current_budgets,
            &ignored_categories,
            &rollover_disabled_categories,
            &items,
            total_overspent,
            total_rollover,
            budget_start_date.as_deref(),
        );
        let cleared_months = calculate_cleared_months(
            transactions,
            &months,
            archived,
            budget_start_date.as_deref(),
        );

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
            all_budgets,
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
        self.months
            .get(self.selected_month_idx)
            .map(|s| s.as_str())
            .unwrap_or("")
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

    pub fn select_month_by_index(
        &mut self,
        idx: usize,
        transactions: &[Transaction],
        archived: &[String],
    ) {
        if idx < self.months.len() {
            self.selected_month_idx = idx;
            self.update_items(transactions, archived);
        }
    }

    pub fn refresh(&mut self, transactions: &[Transaction], archived: &[String]) {
        self.rollover_cache = build_rollover_cache(
            transactions,
            archived,
            &self.all_budgets,
            self.budget_start_date.as_deref(),
            &self.rollover_disabled_categories,
        );
        self.cleared_months = calculate_cleared_months(
            transactions,
            &self.months,
            archived,
            self.budget_start_date.as_deref(),
        );
        self.update_items(transactions, archived);
    }

    fn update_items(&mut self, transactions: &[Transaction], archived: &[String]) {
        let month = self.selected_month().to_string();
        let (items, total_overspent) = build_budget_items(
            transactions,
            &month,
            archived,
            &self.category_order,
            &self.all_budgets,
            &self.hidden_categories,
            &self.ignored_categories,
            &self.folded_headers,
            &self.schedules,
            &self.targets,
            &self.rollover_cache,
            self.budget_start_date.as_deref(),
        );
        self.items = items;
        let current_budgets = self.all_budgets.get(&month).cloned().unwrap_or_default();
        let total_rollover = self
            .rollover_cache
            .get(&month)
            .map(|r| r.total_rollover)
            .unwrap_or(Decimal::ZERO);
        self.stats = calculate_complete_stats(
            transactions,
            &month,
            archived,
            &current_budgets,
            &self.ignored_categories,
            &self.rollover_disabled_categories,
            &self.items,
            total_overspent,
            total_rollover,
            self.budget_start_date.as_deref(),
        );
        self.scroll_state = ScrollbarState::new(self.items.len());
        let selected = self.table_state.selected().unwrap_or(0);
        if !self.items.is_empty() {
            self.table_state
                .select(Some(selected.min(self.items.len() - 1)));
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
        let Some(selected) = self.table_state.selected() else {
            return;
        };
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
        let Some(selected) = self.table_state.selected() else {
            return;
        };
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

    pub fn add_category(
        &mut self,
        name: String,
        transactions: &[Transaction],
        archived: &[String],
    ) {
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

    pub fn delete_header(
        &mut self,
        transactions: &[Transaction],
        archived: &[String],
    ) -> Option<String> {
        let Some(selected) = self.table_state.selected() else {
            return None;
        };
        let Some(item) = self.items.get(selected) else {
            return None;
        };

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

    pub fn delete_category(
        &mut self,
        category: &str,
        transactions: &[Transaction],
        archived: &[String],
    ) {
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
        self.table_state
            .selected()
            .and_then(|i| self.items.get(i))
            .and_then(|item| match item {
                BudgetItem::Category(cs) => Some(cs.category.as_str()),
                BudgetItem::Header(_, _) => None,
            })
    }

    pub fn selected_header(&self) -> Option<&str> {
        self.table_state
            .selected()
            .and_then(|i| self.items.get(i))
            .and_then(|item| match item {
                BudgetItem::Header(name, _) => Some(name.as_str()),
                BudgetItem::Category(_) => None,
            })
    }

    pub fn selected_category_sum(&self) -> Option<&CategorySum> {
        self.table_state
            .selected()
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

    pub fn toggle_fold(
        &mut self,
        header: &str,
        transactions: &[Transaction],
        archived: &[String],
    ) -> bool {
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
        self.all_budgets
            .entry(month)
            .or_default()
            .insert(category.to_string(), amount);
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

    pub fn update_budgets(
        &mut self,
        all_budgets: HashMap<String, HashMap<String, Decimal>>,
        transactions: &[Transaction],
        archived: &[String],
    ) {
        self.all_budgets = all_budgets;
        self.rollover_cache = build_rollover_cache(
            transactions,
            archived,
            &self.all_budgets,
            self.budget_start_date.as_deref(),
            &self.rollover_disabled_categories,
        );
        self.update_items(transactions, archived);
    }

    pub fn update_targets(
        &mut self,
        targets: Vec<CategoryTarget>,
        transactions: &[Transaction],
        archived: &[String],
    ) {
        self.targets = targets;
        self.update_items(transactions, archived);
    }

    pub fn toggle_hidden(
        &mut self,
        category: &str,
        transactions: &[Transaction],
        archived: &[String],
    ) -> bool {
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

    pub fn toggle_ignored(
        &mut self,
        category: &str,
        transactions: &[Transaction],
        archived: &[String],
    ) -> bool {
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

    pub fn toggle_rollover(
        &mut self,
        category: &str,
        transactions: &[Transaction],
        archived: &[String],
    ) -> bool {
        let category = category.to_string();
        if let Some(pos) = self
            .rollover_disabled_categories
            .iter()
            .position(|c| c == &category)
        {
            self.rollover_disabled_categories.remove(pos);
            self.rollover_cache = build_rollover_cache(
                transactions,
                archived,
                &self.all_budgets,
                self.budget_start_date.as_deref(),
                &self.rollover_disabled_categories,
            );
            self.update_items(transactions, archived);
            false
        } else {
            self.rollover_disabled_categories.push(category);
            self.rollover_cache = build_rollover_cache(
                transactions,
                archived,
                &self.all_budgets,
                self.budget_start_date.as_deref(),
                &self.rollover_disabled_categories,
            );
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
                        let entry = category_totals
                            .entry(cat.clone())
                            .or_insert((Decimal::ZERO, 0));
                        entry.0 += amount;
                        entry.1 += 1;
                    }
                }
                category_totals
                    .into_iter()
                    .filter(|(_, (_, count))| *count > 0)
                    .map(|(cat, (total, count))| (cat, (total / Decimal::from(count)).round_dp(2)))
                    .collect()
            }
            BulkBudgetOption::Needed => self
                .items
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
                .collect(),
            BulkBudgetOption::Net => self
                .items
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
                .collect(),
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

    pub fn handle_mouse_click(
        &mut self,
        col: u16,
        row: u16,
        area: Rect,
    ) -> Option<BudgetClickAction> {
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
            Constraint::Length(3),
        ])
        .split(area);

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
            spans.push(ratatui::text::Span::styled(
                " ← ",
                Style::new().fg(Color::Yellow),
            ));
        } else {
            spans.push(ratatui::text::Span::raw("   "));
        }

        for month in self.months.iter().skip(start_idx).take(end_idx - start_idx) {
            let is_future = is_future_month(month, &self.current_month);
            let is_current = month == &self.current_month;
            let is_cleared = self.cleared_months.contains(month);
            let style = if month == selected_month {
                if is_future {
                    Style::new()
                        .fg(Color::Magenta)
                        .add_modifier(Modifier::REVERSED)
                } else {
                    Style::new()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::REVERSED)
                }
            } else if is_current {
                Style::new()
                    .fg(Color::White)
                    .add_modifier(Modifier::UNDERLINED)
            } else if is_future {
                Style::new().fg(Color::Rgb(140, 110, 170))
            } else {
                Style::new().fg(Color::Gray)
            };
            let cleared_indicator = if is_cleared { "✓" } else { " " };
            spans.push(ratatui::text::Span::styled(
                format!("{}{} ", cleared_indicator, month),
                style,
            ));
        }

        if show_right_arrow {
            spans.push(ratatui::text::Span::styled(
                " → ",
                Style::new().fg(Color::Yellow),
            ));
        }

        let tabs_text = Text::from(Line::from(spans));
        let tabs = Paragraph::new(tabs_text).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border_style)
                .title(" Budget ")
                .title_style(Style::new().bold()),
        );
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
            ratatui::text::Span::styled(
                format!("{:.2}", self.stats.total_rollover),
                rollover_style,
            ),
            ratatui::text::Span::styled("  Inflow: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(
                format!("{:.2}", self.stats.total_inflow),
                Style::new().fg(Color::Green),
            ),
            ratatui::text::Span::styled("  Available: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(format!("{:.2}", available), Style::new().fg(Color::Green)),
            ratatui::text::Span::styled("  Budgeted: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(format!("{:.2}", self.stats.total_budgeted), Style::new()),
            ratatui::text::Span::styled("  Overspent: ", Style::new().fg(Color::DarkGray)),
            ratatui::text::Span::styled(
                format!("{:.2}", self.stats.total_overspent),
                overspent_style,
            ),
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
            Cell::from(format!("{:>10}", "Rollover")),
            Cell::from(format!("{:>10}", "Inflow")),
            Cell::from(format!("{:>10}", "Outflow")),
            Cell::from(format!("{:>10}", "Net")),
            Cell::from(format!("{:>10}", "Needed")),
            Cell::from(format!("{:>10}", "Budget")),
            Cell::from(format!("{:>10}", "Balance")),
            Cell::from(""),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let max_category = {
            let mut max = 8_u16;
            for item in &self.items {
                let name = match item {
                    BudgetItem::Header(name, _) => name,
                    BudgetItem::Category(cs) => &cs.category,
                };
                max = max.max(name.width() as u16 + 4);
            }
            max
        };

        let ignored_categories = &self.ignored_categories;
        let hidden_categories = &self.hidden_categories;
        let rows: Vec<Row> = self
            .items
            .iter()
            .map(|item| match item {
                BudgetItem::Header(name, aggregate) => render_header_row(name, aggregate),
                BudgetItem::Category(cs) => {
                    let is_greyed = ignored_categories.contains(&cs.category)
                        || hidden_categories.contains(&cs.category);
                    let rollover_disabled =
                        self.rollover_disabled_categories.contains(&cs.category);
                    render_category_row(cs, is_greyed, rollover_disabled)
                }
            })
            .collect();

        // Status column is 2 chars wide (●) so row highlight extends 1 char past the indicator
        let widths = [
            Constraint::Fill(max_category),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(2),
        ];

        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(
                Style::new()
                    .add_modifier(Modifier::REVERSED)
                    .fg(Color::Cyan),
            )
            // Highlight extends 1 char left of content for visual padding
            .highlight_symbol(" ")
            .highlight_spacing(HighlightSpacing::Always)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(border_style)
                    // Left padding 1, right padding 2 to clear the scrollbar
                    .padding(Padding::new(1, 2, 0, 0)),
            );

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

        let category_sums: Vec<&CategorySum> = self
            .items
            .iter()
            .filter_map(|item| match item {
                BudgetItem::Category(cs) if !self.ignored_categories.contains(&cs.category) => {
                    Some(cs)
                }
                _ => None,
            })
            .collect();

        let mut total_rollover = Decimal::ZERO;
        let mut total_inflow = Decimal::ZERO;
        let mut total_outflow = Decimal::ZERO;
        let mut total_budget = Decimal::ZERO;
        let mut has_budget = false;
        let mut total_needed = Decimal::ZERO;
        let mut total_balance = Decimal::ZERO;

        for cs in &category_sums {
            let is_rollover_disabled = self.rollover_disabled_categories.contains(&cs.category);
            total_inflow += cs.inflow;
            total_outflow += cs.outflow;
            if !is_rollover_disabled {
                total_rollover += cs.rollover;
                if let Some(b) = cs.budget {
                    total_budget += b;
                    has_budget = true;
                }
                total_needed += cs.needed();
                total_balance += cs.balance();
            }
        }

        let total_net = total_inflow - total_outflow;

        let bold = Style::new().bold();
        let totals_row = Row::new(vec![
            Cell::from("   Total").style(bold),
            Cell::from(format_amount(total_rollover)).style(amount_style(total_rollover).bold()),
            Cell::from(format_amount(total_inflow)).style(amount_style(total_inflow).bold()),
            Cell::from(format_amount(total_outflow)).style(amount_style(-total_outflow).bold()),
            Cell::from(format_amount(total_net)).style(amount_style(total_net).bold()),
            Cell::from(format_amount(total_needed)).style(bold),
            Cell::from(if has_budget {
                format_amount(total_budget)
            } else {
                "          ".to_string()
            })
            .style(bold),
            Cell::from(format_amount(total_balance)).style(amount_style(total_balance).bold()),
            Cell::from(""),
        ]);

        let totals_table = Table::new(vec![totals_row], widths).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border_style)
                .padding(Padding::new(1, 2, 0, 0)),
        );

        frame.render_widget(totals_table, layout[3]);
    }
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
    fn test_balance_urgency_funded_when_balance_gte_needed() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(50),
            inflow: Decimal::ZERO,
            outflow: dec!(50),
            budget: Some(dec!(100)),
            scheduled_due: dec!(50),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.balance_urgency(), BalanceUrgency::Funded);
    }

    #[test]
    fn test_balance_urgency_warning_when_balance_lt_needed() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(60),
            inflow: Decimal::ZERO,
            outflow: dec!(50),
            budget: Some(dec!(50)),
            scheduled_due: dec!(50),
            scheduled_savings_needed: dec!(100),
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.balance_urgency(), BalanceUrgency::Warning);
    }

    #[test]
    fn test_balance_urgency_critical_when_balance_negative() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(150),
            budget: Some(dec!(100)),
            scheduled_due: dec!(50),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.balance_urgency(), BalanceUrgency::Critical);
    }

    #[test]
    fn test_balance_urgency_critical_when_balance_lt_scheduled_due() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(50),
            budget: Some(dec!(50)),
            scheduled_due: dec!(100),
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.balance_urgency(), BalanceUrgency::Critical);
    }

    #[test]
    fn test_balance_urgency_funded_when_budget_gte_needed() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(100),
            budget: Some(dec!(100)),
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.balance(), Decimal::ZERO);
        assert_eq!(cs.needed(), dec!(100));
        assert_eq!(cs.balance_urgency(), BalanceUrgency::Funded);
    }

    #[test]
    fn test_budget_view_initialization() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-02-15", "Food", dec!(-30)),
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

        let mut budget = BudgetView::new(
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
    fn test_balance_includes_rollover_net_and_budget() {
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
        assert_eq!(cs.balance(), dec!(120));
    }

    #[test]
    fn test_balance_with_negative_rollover() {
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
        assert_eq!(cs.balance(), dec!(50));
    }

    #[test]
    fn test_balance_with_no_budget() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(50),
            inflow: Decimal::ZERO,
            outflow: dec!(100),
            budget: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.balance(), dec!(-50));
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
    fn test_month_stats_difference_includes_overspent() {
        let stats = MonthStats {
            total_inflow: dec!(1000),
            total_budgeted: dec!(800),
            total_needed: Decimal::ZERO,
            total_overspent: dec!(150),
            total_rollover: Decimal::ZERO,
            transaction_count: 10,
        };
        assert_eq!(stats.difference(), dec!(50));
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
    fn test_rollover_disabled_balance_adds_to_inflow() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-01-20", "Savings", dec!(-100)),
        ];

        let mut budget = BudgetView::new(
            &transactions,
            &[],
            vec![],
            HashMap::new(),
            vec![],
            vec![],
            vec!["Savings".to_string()],
            vec![],
            vec![],
            vec![],
            None,
        );

        budget.go_to_month("2025-01", &transactions, &[]);

        assert_eq!(budget.stats.total_inflow, dec!(-100));
    }
}
