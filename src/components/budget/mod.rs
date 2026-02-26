pub mod calculations;
pub mod rollover;

use std::collections::{HashMap, HashSet};

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span, Text},
    widgets::{
        Block, BorderType, Borders, Cell, HighlightSpacing, Padding, Paragraph, Row, Scrollbar,
        ScrollbarOrientation, ScrollbarState, Table, TableState,
    },
};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use unicode_width::UnicodeWidthStr;

use crate::action::BulkBudgetOption;
use crate::filter::FilterState;
use crate::models::{CategoryTarget, ScheduledTransaction, Transaction};
use crate::navigation::{DEFAULT_VIEWPORT, ListNavigable, adjust_table_offset};
use crate::state::AppState;

use calculations::extract_month;
pub use calculations::{
    AMOUNT_COLUMN_WIDTH, DEFAULT_VISIBLE_MONTHS, MONTH_TAB_WIDTH, activity_style,
    build_budget_items, build_months_list, calculate_cleared_accounts, calculate_cleared_months,
    current_month, format_amount, is_auto_generated_header, is_future_month, previous_month,
    render_category_row, render_header_row,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObligationStatus {
    Green,
    Yellow,
    Red,
    Hidden,
}

impl ObligationStatus {
    pub fn worst(self, other: Self) -> Self {
        if self == Self::Hidden {
            other
        } else if other == Self::Hidden {
            self
        } else {
            self.max(other)
        }
    }
}

#[derive(Clone, Debug)]
pub struct CategorySum {
    pub category: String,
    pub rollover: Decimal,
    pub inflow: Decimal,
    pub outflow: Decimal,
    pub budget: Option<Decimal>,
    pub avg_12m_spending: Option<Decimal>,
    pub scheduled_due: Decimal,
    pub scheduled_savings_needed: Decimal,
    /// Accumulated savings already reserved for future scheduled payments
    pub scheduled_savings_accumulated: Decimal,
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

    pub fn obligations(&self) -> Decimal {
        self.scheduled_due
            + self.scheduled_savings_needed
            + self.scheduled_savings_accumulated
            + self.target_needed
    }

    pub fn available(&self) -> Decimal {
        let balance = self.balance();
        if balance < Decimal::ZERO {
            balance
        } else {
            (balance - self.obligations()).max(Decimal::ZERO)
        }
    }

    pub fn needed(&self) -> Decimal {
        // scheduled_due can be covered by existing funds (rollover + net)
        // Note: net can be negative (overspending), which increases the uncovered amount
        let available_for_due = self.rollover + self.net();
        let uncovered_due = (self.scheduled_due - available_for_due).max(Decimal::ZERO);

        // For savings, the status check uses: budget + net >= savings_need
        // So we need: budget >= savings_need - net
        // When net is negative, this increases the needed amount
        let savings_need = self.scheduled_savings_needed + self.target_needed;
        let needed_for_savings = (savings_need - self.net()).max(Decimal::ZERO);

        // Return the maximum of the two requirements
        uncovered_due.max(needed_for_savings)
    }

    pub fn obligation_status(&self) -> ObligationStatus {
        let obligations = self.obligations();
        if obligations == Decimal::ZERO {
            return ObligationStatus::Hidden;
        }

        // Red: can't cover immediate payments with total balance
        let balance = self.balance();
        if balance < self.scheduled_due {
            return ObligationStatus::Red;
        }

        // For savings obligations, check if this month's contribution covers the need
        // scheduled_savings_needed already accounts for accumulated savings,
        // so we compare against budget + net (this month's contribution), not total balance
        let savings_contribution = self.budget.unwrap_or(Decimal::ZERO) + self.net();
        let savings_need = self.scheduled_savings_needed + self.target_needed;

        if savings_contribution >= savings_need {
            ObligationStatus::Green
        } else {
            ObligationStatus::Yellow
        }
    }
}

pub fn aggregate_category_sums(sums: &[&CategorySum]) -> CategorySum {
    let mut rollover = Decimal::ZERO;
    let mut inflow = Decimal::ZERO;
    let mut outflow = Decimal::ZERO;
    let mut budget = Decimal::ZERO;
    let mut has_budget = false;
    let mut avg_12m_spending = Decimal::ZERO;
    let mut has_avg_budget = false;
    let mut scheduled_due = Decimal::ZERO;
    let mut scheduled_savings_needed = Decimal::ZERO;
    let mut scheduled_savings_accumulated = Decimal::ZERO;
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
        if let Some(avg) = sum.avg_12m_spending {
            avg_12m_spending += avg;
            has_avg_budget = true;
        }
        scheduled_due += sum.scheduled_due;
        scheduled_savings_needed += sum.scheduled_savings_needed;
        scheduled_savings_accumulated += sum.scheduled_savings_accumulated;
        target_needed += sum.target_needed;
        all_cleared = all_cleared && sum.all_cleared;
    }

    CategorySum {
        category: String::new(),
        rollover,
        inflow,
        outflow,
        budget: if has_budget { Some(budget) } else { None },
        avg_12m_spending: if has_avg_budget {
            Some(avg_12m_spending)
        } else {
            None
        },
        scheduled_due,
        scheduled_savings_needed,
        scheduled_savings_accumulated,
        target_needed,
        all_cleared,
    }
}

pub enum BudgetItem {
    Header(String, Option<CategorySum>, ObligationStatus),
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
    pub inflow_categories: Vec<String>,
    pub folded_headers: Vec<String>,
    pub items: Vec<BudgetItem>,
    pub all_category_sums: Vec<CategorySum>,
    pub table_state: TableState,
    pub scroll_state: ScrollbarState,
    pub all_budgets: HashMap<String, HashMap<String, Decimal>>,
    pub schedules: Vec<ScheduledTransaction>,
    pub targets: Vec<CategoryTarget>,
    pub budget_start_date: Option<String>,
    pub buffer_target: Option<Decimal>,
    pub net_worth: Decimal,
    pub prev_net_worth: Decimal,
    viewport_height: usize,
    cleared_months: HashSet<String>,
    pub filter: FilterState,
    filtered_indices: Vec<usize>,
}

/// Calculates budget-adjusted net worth for a given month.
///
/// Sums the last known balance for each non-archived account up to the month end,
/// then subtracts the amounts of `next_month` transactions dated in this month.
/// Those transactions are part of the running balance but belong to the next
/// month's budget, so their effect is removed from this month's net worth.
///
/// Transactions are expected in DESC order (date DESC, id DESC). For each account,
/// the first transaction encountered for a given date is kept (highest ID = latest
/// transaction of the day), so same-date transactions don't overwrite it.
fn calculate_net_worth(transactions: &[Transaction], archived: &[String], month: &str) -> Decimal {
    let month_end = format!("{}-31", month);
    let mut account_last: HashMap<&str, (&str, Decimal)> = HashMap::new();
    let mut next_month_adjustment = Decimal::ZERO;
    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        // Compare only the date portion (YYYY-MM-DD, first 10 chars) to handle
        // timestamps like "2025-12-31T00:00:00Z" where the T suffix would cause
        // "2025-12-31T00:00:00Z" > "2025-12-31" in string comparison.
        let t_date = &t.date[..t.date.len().min(10)];
        if t_date <= month_end.as_str() {
            let entry = account_last
                .entry(&t.account_name)
                .or_insert((t_date, t.balance));
            if t_date > entry.0 {
                *entry = (t_date, t.balance);
            }
        }
        // Subtract amounts of next_month transactions in THIS month.
        // These are included in the running balance but belong to the next month's
        // budget. extract_month gets "YYYY-MM" from the date string.
        if t.next_month && extract_month(&t.date) == month {
            next_month_adjustment += t.amount;
        }
    }
    let raw: Decimal = account_last.values().map(|(_, bal)| *bal).sum();
    raw - next_month_adjustment
}

/// Formats a decimal as a fixed-width compact change string (e.g. "+1200" or " -500").
fn format_decimal_compact(value: Decimal) -> String {
    let abs_val = value.abs().round();
    if value >= Decimal::ZERO {
        format!("{:>8}", format!("+{}", abs_val))
    } else {
        format!("{:>8}", format!("-{}", abs_val))
    }
}

impl BudgetView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        transactions: &[Transaction],
        archived: &[String],
        category_order: Vec<String>,
        all_budgets: HashMap<String, HashMap<String, Decimal>>,
        hidden_categories: Vec<String>,
        ignored_categories: Vec<String>,
        inflow_categories: Vec<String>,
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
        let months = build_months_list(transactions, archived, budget_start_date.as_deref());

        let selected_month_idx = months.iter().position(|m| m == &cur_month).unwrap_or(0);
        let month_scroll_offset = selected_month_idx.saturating_sub(DEFAULT_VISIBLE_MONTHS / 2);
        let selected_month = months
            .get(selected_month_idx)
            .map(|s| s.as_str())
            .unwrap_or("");
        let (items, all_category_sums, _, _) = build_budget_items(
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
            &inflow_categories,
            budget_start_date.as_deref(),
            &cur_month,
        );

        let mut table_state = TableState::default();
        if !items.is_empty() {
            table_state.select(Some(0));
        }

        let len = items.len();
        let cleared_months = calculate_cleared_months(
            transactions,
            &months,
            archived,
            budget_start_date.as_deref(),
        );

        let net_worth = calculate_net_worth(transactions, archived, selected_month);
        let prev_net_worth = previous_month(selected_month)
            .as_deref()
            .map(|pm| calculate_net_worth(transactions, archived, pm))
            .unwrap_or(Decimal::ZERO);

        Self {
            months,
            current_month: cur_month,
            selected_month_idx,
            month_scroll_offset,
            category_order,
            hidden_categories,
            ignored_categories,
            inflow_categories,
            folded_headers,
            items,
            all_category_sums,
            table_state,
            scroll_state: ScrollbarState::new(len),
            all_budgets,
            schedules,
            targets,
            budget_start_date,
            buffer_target: None,
            net_worth,
            prev_net_worth,
            viewport_height: DEFAULT_VIEWPORT,
            cleared_months,
            filter: FilterState::new(),
            filtered_indices: (0..len).collect(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn refresh_data(
        &mut self,
        transactions: &[Transaction],
        archived: &[String],
        category_order: Vec<String>,
        all_budgets: HashMap<String, HashMap<String, Decimal>>,
        hidden_categories: Vec<String>,
        ignored_categories: Vec<String>,
        inflow_categories: Vec<String>,
        schedules: Vec<ScheduledTransaction>,
        targets: Vec<CategoryTarget>,
        budget_start_date: Option<String>,
    ) {
        let category_order: Vec<String> = category_order
            .into_iter()
            .filter(|e| !is_header_entry(e) || !is_auto_generated_header(header_name(e)))
            .collect();
        let cur_month = current_month();
        let months = build_months_list(transactions, archived, budget_start_date.as_deref());

        let prev_selected_month = self.selected_month().to_string();
        let selected_month_idx = months
            .iter()
            .position(|m| m == &prev_selected_month)
            .or_else(|| months.iter().position(|m| m == &cur_month))
            .unwrap_or(0);

        let selected_month = months.get(selected_month_idx).cloned().unwrap_or_default();

        self.months = months;
        self.current_month = cur_month;
        self.selected_month_idx = selected_month_idx;
        self.category_order = category_order;
        self.hidden_categories = hidden_categories;
        self.ignored_categories = ignored_categories;
        self.inflow_categories = inflow_categories;
        self.all_budgets = all_budgets;
        self.schedules = schedules;
        self.targets = targets;
        self.budget_start_date = budget_start_date;

        let (items, all_category_sums, _, _) = build_budget_items(
            transactions,
            &selected_month,
            archived,
            &self.category_order,
            &self.all_budgets,
            &self.hidden_categories,
            &self.ignored_categories,
            &self.folded_headers,
            &self.schedules,
            &self.targets,
            &self.inflow_categories,
            self.budget_start_date.as_deref(),
            &self.current_month,
        );

        self.items = items;
        self.all_category_sums = all_category_sums;

        self.cleared_months = calculate_cleared_months(
            transactions,
            &self.months,
            archived,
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
        self.cleared_months = calculate_cleared_months(
            transactions,
            &self.months,
            archived,
            self.budget_start_date.as_deref(),
        );
        self.update_items(transactions, archived);
    }

    /// Updates the filtered indices based on the current filter query.
    pub fn update_filter(&mut self) {
        // Remember current selection before updating
        let current_selection = self.table_state.selected();

        if self.filter.has_filter() {
            self.filtered_indices = self.filter.filter_indices(&self.items, |item| match item {
                BudgetItem::Header(name, _, _) => name.clone(),
                BudgetItem::Category(sum) => sum.category.clone(),
            });
        } else {
            self.filtered_indices = (0..self.items.len()).collect();
        }

        // Preserve selection if the item is still visible, otherwise select first item
        let selection_visible =
            current_selection.is_some_and(|sel| self.filtered_indices.contains(&sel));
        if !selection_visible && let Some(&first_idx) = self.filtered_indices.first() {
            self.table_state.select(Some(first_idx));
        }
        self.scroll_state = ScrollbarState::new(self.filtered_indices.len());
    }

    fn update_items(&mut self, transactions: &[Transaction], archived: &[String]) {
        let month = self.selected_month().to_string();
        let (items, all_category_sums, _, _) = build_budget_items(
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
            &self.inflow_categories,
            self.budget_start_date.as_deref(),
            &self.current_month,
        );
        self.items = items;
        self.all_category_sums = all_category_sums;

        self.net_worth = calculate_net_worth(transactions, archived, &month);
        self.prev_net_worth = previous_month(&month)
            .as_deref()
            .map(|pm| calculate_net_worth(transactions, archived, pm))
            .unwrap_or(Decimal::ZERO);

        // Re-apply filter after items change
        if self.filter.has_filter() {
            self.filtered_indices = self.filter.filter_indices(&self.items, |item| match item {
                BudgetItem::Header(name, _, _) => name.clone(),
                BudgetItem::Category(sum) => sum.category.clone(),
            });
        } else {
            self.filtered_indices = (0..self.items.len()).collect();
        }

        self.scroll_state = ScrollbarState::new(self.filtered_indices.len());
        let selected = self.table_state.selected().unwrap_or(0);
        // Try to keep current selection if it's still in filtered list
        if self.position_in_filtered(selected).is_some() {
            // Selection is still valid
        } else if let Some(&first_idx) = self.filtered_indices.first() {
            self.table_state.select(Some(first_idx));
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

    /// Returns the position of the given item index in filtered_indices, if present.
    fn position_in_filtered(&self, item_idx: usize) -> Option<usize> {
        self.filtered_indices.iter().position(|&i| i == item_idx)
    }

    /// Returns the current selection position in filtered_indices.
    fn current_filtered_pos(&self) -> usize {
        self.table_state
            .selected()
            .and_then(|idx| self.position_in_filtered(idx))
            .unwrap_or(0)
    }

    /// Selects an item by its position in filtered_indices.
    fn select_filtered_pos(&mut self, pos: usize) {
        if let Some(&item_idx) = self.filtered_indices.get(pos) {
            self.table_state.select(Some(item_idx));
            self.scroll_state = self.scroll_state.position(pos);
        }
    }

    pub fn next(&mut self) {
        if self.filtered_indices.is_empty() {
            return;
        }
        let current_pos = self.current_filtered_pos();
        let new_pos = (current_pos + 1).min(self.filtered_indices.len() - 1);
        self.select_filtered_pos(new_pos);
        self.adjust_scroll(new_pos);
    }

    pub fn previous(&mut self) {
        if self.filtered_indices.is_empty() {
            return;
        }
        let new_pos = self.current_filtered_pos().saturating_sub(1);
        self.select_filtered_pos(new_pos);
        self.adjust_scroll(new_pos);
    }

    pub fn page_down(&mut self, page_size: usize) {
        if self.filtered_indices.is_empty() {
            return;
        }
        let current_offset = self.table_state.offset();
        let current_pos = self.current_filtered_pos();
        let new_pos = (current_pos + page_size).min(self.filtered_indices.len() - 1);
        self.select_filtered_pos(new_pos);
        let new_offset =
            (current_offset + page_size).min(self.filtered_indices.len().saturating_sub(1));
        *self.table_state.offset_mut() = new_offset;
    }

    pub fn page_up(&mut self, page_size: usize) {
        if self.filtered_indices.is_empty() {
            return;
        }
        let current_offset = self.table_state.offset();
        let new_pos = self.current_filtered_pos().saturating_sub(page_size);
        self.select_filtered_pos(new_pos);
        let new_offset = current_offset.saturating_sub(page_size);
        *self.table_state.offset_mut() = new_offset;
    }

    fn adjust_scroll(&mut self, new_selection: usize) {
        adjust_table_offset(&mut self.table_state, new_selection, self.viewport_height);
    }

    fn order_key_for_item(&self, item: &BudgetItem) -> String {
        match item {
            BudgetItem::Header(name, ..) => make_header_entry(name),
            BudgetItem::Category(sum) => sum.category.clone(),
        }
    }

    fn find_header_section_end(&self, header_pos: usize) -> usize {
        for (i, entry) in self.category_order.iter().enumerate().skip(header_pos + 1) {
            if is_header_entry(entry) {
                return i;
            }
        }
        self.category_order.len()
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
        let next_item = &self.items[selected + 1];
        let next_key = self.order_key_for_item(next_item);

        let Some(pos) = self.category_order.iter().position(|c| c == &key) else {
            return;
        };
        let Some(next_pos) = self.category_order.iter().position(|c| c == &next_key) else {
            return;
        };

        if let BudgetItem::Header(name, ..) = next_item
            && self.folded_headers.contains(name)
        {
            let end_pos = self.find_header_section_end(next_pos);
            let item = self.category_order.remove(pos);
            let insert_pos = if pos < next_pos { end_pos - 1 } else { end_pos };
            self.category_order.insert(insert_pos, item);
            self.update_items(transactions, archived);
            self.table_state.select(Some(selected + 1));
            self.scroll_state = self.scroll_state.position(selected + 1);
            return;
        }

        self.category_order.swap(pos, next_pos);
        self.update_items(transactions, archived);
        self.table_state.select(Some(selected + 1));
        self.scroll_state = self.scroll_state.position(selected + 1);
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
        let prev_item = &self.items[selected - 1];
        let prev_key = self.order_key_for_item(prev_item);

        let Some(pos) = self.category_order.iter().position(|c| c == &key) else {
            return;
        };
        let Some(prev_pos) = self.category_order.iter().position(|c| c == &prev_key) else {
            return;
        };

        if let BudgetItem::Header(name, ..) = prev_item
            && self.folded_headers.contains(name)
        {
            let item = self.category_order.remove(pos);
            self.category_order.insert(prev_pos, item);
            self.update_items(transactions, archived);
            self.table_state.select(Some(selected - 1));
            self.scroll_state = self.scroll_state.position(selected - 1);
            return;
        }

        self.category_order.swap(pos, prev_pos);
        self.update_items(transactions, archived);
        self.table_state.select(Some(selected - 1));
        self.scroll_state = self.scroll_state.position(selected - 1);
    }

    fn ensure_order_complete(&mut self) {
        for item in &self.items {
            let key = match item {
                BudgetItem::Header(name, ..) => {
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
        let selected = self.table_state.selected()?;
        let item = self.items.get(selected)?;

        if let BudgetItem::Header(name, ..) = item {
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
        rename_in_list(&mut self.inflow_categories, old_name, new_name);
        for target in &mut self.targets {
            if target.category_name == old_name {
                target.category_name = new_name.to_string();
                target.id = format!("target-{}", new_name);
            }
        }
        for month_budgets in self.all_budgets.values_mut() {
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
            if let BudgetItem::Header(name, ..) = item
                && *name == old_name
            {
                *name = new_name.to_string();
            }
        }
    }

    pub fn selected_category(&self) -> Option<&str> {
        self.table_state
            .selected()
            .and_then(|i| self.items.get(i))
            .and_then(|item| match item {
                BudgetItem::Category(cs) => Some(cs.category.as_str()),
                BudgetItem::Header(..) => None,
            })
    }

    pub fn selected_header(&self) -> Option<&str> {
        self.table_state
            .selected()
            .and_then(|i| self.items.get(i))
            .and_then(|item| match item {
                BudgetItem::Header(name, ..) => Some(name.as_str()),
                BudgetItem::Category(_) => None,
            })
    }

    pub fn selected_category_sum(&self) -> Option<&CategorySum> {
        self.table_state
            .selected()
            .and_then(|i| self.items.get(i))
            .and_then(|item| match item {
                BudgetItem::Category(cs) => Some(cs),
                BudgetItem::Header(..) => None,
            })
    }

    /// Returns the category names under a specific header, in order.
    /// Only includes normal (non-hidden, non-ignored) categories.
    pub fn categories_under_header(&self, header: &str) -> Vec<String> {
        let mut found_header = false;
        let mut categories = Vec::new();

        for entry in &self.category_order {
            if is_header_entry(entry) {
                if found_header {
                    // Reached next header, stop
                    break;
                }
                if header_name(entry) == header {
                    found_header = true;
                }
            } else if found_header {
                // This is a category under our header
                if !self.hidden_categories.contains(entry)
                    && !self.ignored_categories.contains(entry)
                {
                    categories.push(entry.clone());
                }
            }
        }

        categories
    }

    /// Returns aggregated CategorySum for the selected header's categories.
    pub fn selected_header_sum(&self) -> Option<CategorySum> {
        let header = self.selected_header()?;
        let categories = self.categories_under_header(header);

        if categories.is_empty() {
            return None;
        }

        let sums: Vec<&CategorySum> = self
            .all_category_sums
            .iter()
            .filter(|cs| categories.contains(&cs.category))
            .collect();

        if sums.is_empty() {
            return None;
        }

        Some(aggregate_category_sums(&sums))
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

    pub fn set_budget(
        &mut self,
        category: &str,
        amount: Decimal,
        transactions: &[Transaction],
        archived: &[String],
    ) {
        let month = self.selected_month().to_string();
        self.all_budgets
            .entry(month)
            .or_default()
            .insert(category.to_string(), amount);
        self.update_items(transactions, archived);
    }

    pub fn clear_budget(
        &mut self,
        category: &str,
        transactions: &[Transaction],
        archived: &[String],
    ) {
        let month = self.selected_month().to_string();
        if let Some(budgets) = self.all_budgets.get_mut(&month) {
            budgets.remove(category);
        }
        self.update_items(transactions, archived);
    }

    pub fn set_budgets_bulk(
        &mut self,
        budgets: &[(String, Decimal)],
        transactions: &[Transaction],
        archived: &[String],
    ) {
        let month = self.selected_month().to_string();
        let month_budgets = self.all_budgets.entry(month).or_default();
        for (category, amount) in budgets {
            month_budgets.insert(category.clone(), *amount);
        }
        self.update_items(transactions, archived);
    }

    pub fn update_budgets(
        &mut self,
        all_budgets: HashMap<String, HashMap<String, Decimal>>,
        transactions: &[Transaction],
        archived: &[String],
    ) {
        self.all_budgets = all_budgets;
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

    pub fn toggle_inflow_category(
        &mut self,
        category: &str,
        transactions: &[Transaction],
        archived: &[String],
    ) -> bool {
        let category = category.to_string();
        let is_now_inflow =
            if let Some(pos) = self.inflow_categories.iter().position(|c| c == &category) {
                self.inflow_categories.remove(pos);
                false
            } else {
                self.inflow_categories.push(category);
                true
            };
        self.update_items(transactions, archived);
        is_now_inflow
    }

    pub fn get_bulk_budget_assignments(&self, option: BulkBudgetOption) -> Vec<(String, Decimal)> {
        match option {
            BulkBudgetOption::AssignedLastMonth => {
                let Some(prev_month) = previous_month(self.selected_month()) else {
                    return vec![];
                };
                self.all_budgets
                    .get(&prev_month)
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
        if let Some(selected) = self.table_state.selected()
            && let Some(pos) = self.position_in_filtered(selected)
        {
            let half = DEFAULT_VIEWPORT / 2;
            let offset = pos.saturating_sub(half);
            *self.table_state.offset_mut() = offset;
        }
    }

    pub fn home(&mut self) {
        if let Some(&first_idx) = self.filtered_indices.first() {
            self.table_state.select(Some(first_idx));
            self.scroll_state = self.scroll_state.position(0);
            *self.table_state.offset_mut() = 0;
        }
    }

    pub fn end(&mut self) {
        if let Some(&last_idx) = self.filtered_indices.last() {
            let last_pos = self.filtered_indices.len() - 1;
            self.table_state.select(Some(last_idx));
            self.scroll_state = self.scroll_state.position(last_pos);
            *self.table_state.offset_mut() = self
                .filtered_indices
                .len()
                .saturating_sub(self.viewport_height);
        }
    }

    pub fn set_viewport_height(&mut self, height: usize) {
        self.viewport_height = height;
    }

    pub fn handle_mouse_scroll(&mut self, delta: i16) {
        crate::navigation::scroll_table_viewport(
            &mut self.table_state,
            delta,
            self.filtered_indices.len(),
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
        let clicked_pos = scroll_offset + relative_row;

        if clicked_pos < self.filtered_indices.len() {
            let item_idx = self.filtered_indices[clicked_pos];
            self.table_state.select(Some(item_idx));
            self.scroll_state = self.scroll_state.position(clicked_pos);

            if let Some(BudgetItem::Header(name, ..)) = self.items.get(item_idx) {
                let table_content_x = area.x + 1;
                if col >= table_content_x && col < table_content_x + 4 {
                    return Some(BudgetClickAction::ToggleFold(name.clone()));
                }
            }

            return Some(BudgetClickAction::SelectRow);
        }
        None
    }

    /// Renders the buffer progress bar into the stats line.
    ///
    /// Base fill = previous month's end net worth / target (white).
    /// If `budget_diff > 0`: green extension (room left to assign).
    /// If `budget_diff < 0`: red subtraction (overbudgeted, depleting buffer).
    /// Number after bar = `budget_diff` (positive = room left, negative = overbudgeted).
    fn render_buffer_bar(
        &self,
        stats_spans: &mut Vec<ratatui::text::Span<'_>>,
        budget_diff: Decimal,
        area_width: u16,
    ) {
        const BAR_WIDTH: usize = 30;
        const DEFAULT_TARGET: i64 = 100_000;

        let target = self
            .buffer_target
            .unwrap_or_else(|| Decimal::new(DEFAULT_TARGET, 0));
        let stats_text_width: usize = stats_spans.iter().map(|s| s.width()).sum();
        let bar_label = "Buffer: [";
        let change_text = format_decimal_compact(budget_diff);
        let bar_suffix_width = 2 + change_text.len() + 1; // "] " + change + trailing space
        let bar_total_width = bar_label.len() + BAR_WIDTH + bar_suffix_width;
        let area_width = area_width as usize;

        if area_width <= stats_text_width + bar_total_width + 2 {
            return;
        }

        let padding = area_width - stats_text_width - bar_total_width;
        stats_spans.push(ratatui::text::Span::raw(" ".repeat(padding)));
        stats_spans.push(ratatui::text::Span::styled(
            bar_label,
            Style::new().fg(Color::White),
        ));

        let to_cells = |value: Decimal| -> usize {
            if target <= Decimal::ZERO {
                return 0;
            }
            let fraction = (value / target).min(Decimal::ONE).max(Decimal::ZERO);
            let bar_dec = Decimal::new(BAR_WIDTH as i64, 0);
            (fraction * bar_dec).to_usize().unwrap_or(0).min(BAR_WIDTH)
        };

        let base_cells = to_cells(self.prev_net_worth);
        let adjusted_cells = to_cells(self.prev_net_worth + budget_diff);

        if budget_diff >= Decimal::ZERO {
            // Positive: base (white) + green extension + gray
            let green_cells = adjusted_cells.saturating_sub(base_cells);
            let empty_cells = BAR_WIDTH.saturating_sub(adjusted_cells);
            if base_cells > 0 {
                stats_spans.push(ratatui::text::Span::styled(
                    "\u{2588}".repeat(base_cells),
                    Style::new().fg(Color::White),
                ));
            }
            if green_cells > 0 {
                stats_spans.push(ratatui::text::Span::styled(
                    "\u{2588}".repeat(green_cells),
                    Style::new().fg(Color::Green),
                ));
            }
            if empty_cells > 0 {
                stats_spans.push(ratatui::text::Span::styled(
                    "\u{2591}".repeat(empty_cells),
                    Style::new().fg(Color::DarkGray),
                ));
            }
        } else {
            // Negative: base up to adjusted (white) + red subtraction + gray
            let red_cells = base_cells.saturating_sub(adjusted_cells);
            let empty_cells = BAR_WIDTH.saturating_sub(base_cells);
            if adjusted_cells > 0 {
                stats_spans.push(ratatui::text::Span::styled(
                    "\u{2588}".repeat(adjusted_cells),
                    Style::new().fg(Color::White),
                ));
            }
            if red_cells > 0 {
                stats_spans.push(ratatui::text::Span::styled(
                    "\u{2588}".repeat(red_cells),
                    Style::new().fg(Color::Red),
                ));
            }
            if empty_cells > 0 {
                stats_spans.push(ratatui::text::Span::styled(
                    "\u{2591}".repeat(empty_cells),
                    Style::new().fg(Color::DarkGray),
                ));
            }
        }

        stats_spans.push(ratatui::text::Span::styled(
            "] ",
            Style::new().fg(Color::White),
        ));
        stats_spans.push(ratatui::text::Span::styled(
            change_text,
            activity_style(budget_diff),
        ));
        stats_spans.push(ratatui::text::Span::raw(" "));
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
        let (border_style, border_type) = if focused {
            (Style::new().fg(Color::Cyan), BorderType::Double)
        } else {
            (Style::new().fg(Color::DarkGray), BorderType::Plain)
        };

        let layout = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .split(area);

        let viewport_height = layout[2].height.saturating_sub(5) as usize; // header + borders + footer + margin
        self.set_viewport_height(viewport_height);

        let inner_width = layout[0].width.saturating_sub(2) as usize; // subtract borders
        let month_width = MONTH_TAB_WIDTH;
        let total_months = self.months.len();
        let start_idx = self.month_scroll_offset;
        let show_left_arrow = start_idx > 0;

        // Calculate available width for months, accounting for arrows
        let left_arrow_width = 3; // " ← " or "   "
        let right_arrow_width = 3; // " → " if needed

        // First pass: calculate how many months fit assuming no right arrow
        let available_without_right = inner_width.saturating_sub(left_arrow_width);
        let max_months_without_right = available_without_right / month_width;
        let tentative_end = (start_idx + max_months_without_right).min(total_months);

        // If there are more months beyond what fits, we need the right arrow
        let show_right_arrow = tentative_end < total_months;
        let available_width = if show_right_arrow {
            available_without_right.saturating_sub(right_arrow_width)
        } else {
            available_without_right
        };
        let max_visible_months = available_width / month_width;
        let end_idx = (start_idx + max_visible_months).min(total_months);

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

        // Fill remaining space to the right edge (handles integer division remainder)
        let used_width: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        if used_width < inner_width {
            spans.push(ratatui::text::Span::raw(
                " ".repeat(inner_width - used_width),
            ));
        }

        let tabs_text = Text::from(Line::from(spans));
        let tabs = Paragraph::new(tabs_text).block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(border_type)
                .border_style(border_style)
                .title(" Budget ")
                .title_style(Style::new().bold()),
        );
        frame.render_widget(tabs, layout[0]);

        let category_sums: Vec<&CategorySum> = self
            .all_category_sums
            .iter()
            .filter(|cs| !self.ignored_categories.contains(&cs.category))
            .collect();

        let mut total_budget = Decimal::ZERO;
        let mut total_income = Decimal::ZERO;
        let mut total_activity = Decimal::ZERO;

        let mut total_available = Decimal::ZERO;
        let mut footer_obligations = Decimal::ZERO;
        let mut footer_available = Decimal::ZERO;

        for cs in &category_sums {
            let is_inflow = self.inflow_categories.contains(&cs.category);
            if is_inflow {
                total_income += cs.net();
            } else {
                if let Some(b) = cs.budget {
                    total_budget += b;
                }
                total_activity += cs.net();
                footer_obligations += cs.obligations();
                footer_available += cs.available();
                let avail = cs.available();
                if avail > Decimal::ZERO {
                    total_available += avail;
                }
            }
        }

        let net = total_income + total_activity;
        let budget_diff = total_income - total_budget;
        let mut stats_spans = vec![
            ratatui::text::Span::raw(" "),
            ratatui::text::Span::styled("Net: ", Style::new()),
            ratatui::text::Span::styled(
                format!("{:.2}", total_income),
                Style::new().fg(Color::Green),
            ),
            ratatui::text::Span::styled(
                if total_activity < Decimal::ZERO {
                    " - "
                } else {
                    " + "
                },
                Style::new(),
            ),
            ratatui::text::Span::styled(
                format!("{:.2}", total_activity.abs()),
                activity_style(total_activity),
            ),
            ratatui::text::Span::styled(" = ", Style::new()),
            ratatui::text::Span::styled(format!("{:.2}", net), activity_style(net)),
            ratatui::text::Span::styled(" | Budget: ", Style::new()),
            ratatui::text::Span::styled(format!("{:.2}", total_budget), Style::new()),
            ratatui::text::Span::styled(
                format!(" ({:.2})", budget_diff),
                activity_style(budget_diff),
            ),
        ];

        self.render_buffer_bar(&mut stats_spans, budget_diff, area.width);

        frame.render_widget(Paragraph::new(Line::from(stats_spans)), layout[1]);

        let header = Row::new(vec![
            Cell::from("Category"),
            Cell::from(format!("{:>10}", "Budget")),
            Cell::from(format!("{:>10}", "Avg")),
            Cell::from(format!("{:>10}", "Activity")),
            Cell::from(format!("{:>10}", "Obligations")),
            Cell::from(format!("{:>10}", "Available")),
            Cell::from(""),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let max_category = {
            let mut max = 8_u16;
            for &idx in &self.filtered_indices {
                if let Some(item) = self.items.get(idx) {
                    let name = match item {
                        BudgetItem::Header(name, ..) => name,
                        BudgetItem::Category(cs) => &cs.category,
                    };
                    max = max.max(name.width() as u16 + 4);
                }
            }
            max
        };

        let ignored_categories = &self.ignored_categories;
        let hidden_categories = &self.hidden_categories;
        let rows: Vec<Row> = self
            .filtered_indices
            .iter()
            .filter_map(|&idx| self.items.get(idx))
            .map(|item| match item {
                BudgetItem::Header(name, aggregate, worst_status) => {
                    render_header_row(name, aggregate, *worst_status)
                }
                BudgetItem::Category(cs) => {
                    let is_greyed = ignored_categories.contains(&cs.category)
                        || hidden_categories.contains(&cs.category);
                    let is_inflow = self.inflow_categories.contains(&cs.category);
                    render_category_row(cs, is_greyed, is_inflow)
                }
            })
            .collect();

        let widths = [
            Constraint::Fill(max_category),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH), // Avg column
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(2),
        ];

        // Create a render state that maps item index to position in filtered list
        let selected_pos = self
            .table_state
            .selected()
            .and_then(|idx| self.position_in_filtered(idx));
        let mut render_state = TableState::default()
            .with_selected(selected_pos)
            .with_offset(self.table_state.offset());

        let separator_style = Style::new().fg(Color::DarkGray);
        let footer_row = Row::new(vec![
            Cell::from(Text::from(vec![
                Line::from(Span::styled("─".repeat(20), separator_style)),
                Line::from(Span::styled("   Totals", Style::new().bold())),
            ])),
            Cell::from(Text::from(vec![
                Line::from(Span::styled("─".repeat(10), separator_style)),
                Line::from(Span::styled(
                    format_amount(total_budget),
                    Style::new().bold(),
                )),
            ])),
            Cell::from(Text::from(vec![
                Line::from(Span::styled("─".repeat(10), separator_style)),
                Line::from(""),
            ])),
            Cell::from(Text::from(vec![
                Line::from(Span::styled("─".repeat(10), separator_style)),
                Line::from(Span::styled(
                    format_amount(total_activity),
                    activity_style(total_activity).bold(),
                )),
            ])),
            Cell::from(Text::from(vec![
                Line::from(Span::styled("─".repeat(10), separator_style)),
                Line::from(Span::styled(
                    format_amount(footer_obligations),
                    Style::new().bold(),
                )),
            ])),
            Cell::from(Text::from(vec![
                Line::from(Span::styled("─".repeat(10), separator_style)),
                Line::from(Span::styled(
                    format_amount(footer_available),
                    activity_style(footer_available).bold(),
                )),
            ])),
            Cell::from(Text::from(vec![
                Line::from(Span::styled("──", separator_style)),
                Line::from(""),
            ])),
        ])
        .height(2);

        let table = Table::new(rows, widths)
            .header(header)
            .footer(footer_row)
            .row_highlight_style(Style::new().bg(Color::DarkGray))
            .highlight_symbol("│ ")
            .highlight_spacing(HighlightSpacing::Always)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(border_type)
                    .border_style(border_style)
                    .padding(Padding::new(1, 2, 0, 0)),
            );

        frame.render_stateful_widget(table, layout[2], &mut render_state);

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
mod tests {
    use super::*;
    use crate::components::budget::calculations::extract_month;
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
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.net(), dec!(200));
    }

    #[test]
    fn test_category_sum_obligations() {
        let cs = CategorySum {
            category: "Entertainment".to_string(),
            rollover: dec!(100),
            inflow: Decimal::ZERO,
            outflow: dec!(15),
            budget: Some(dec!(200)),
            avg_12m_spending: None,
            scheduled_due: dec!(15),
            scheduled_savings_needed: dec!(30),
            scheduled_savings_accumulated: dec!(50),
            target_needed: dec!(100),
            all_cleared: false,
        };
        // obligations = scheduled_due + scheduled_savings_needed + scheduled_savings_accumulated + target_needed
        // = 15 + 30 + 50 + 100 = 195
        assert_eq!(cs.obligations(), dec!(195));
    }

    #[test]
    fn test_category_sum_available() {
        let cs = CategorySum {
            category: "Entertainment".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(15),
            budget: Some(dec!(200)),
            avg_12m_spending: None,
            scheduled_due: dec!(15),
            scheduled_savings_needed: dec!(30),
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: dec!(100),
            all_cleared: false,
        };
        // balance = 0 + (0 - 15) + 200 = 185
        // obligations = 15 + 30 + 0 + 100 = 145
        // available = 185 - 145 = 40
        assert_eq!(cs.available(), dec!(40));
    }

    #[test]
    fn test_category_sum_available_negative_when_balance_negative() {
        let cs = CategorySum {
            category: "Entertainment".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(100),
            budget: Some(dec!(50)),
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: dec!(100),
            all_cleared: false,
        };
        // balance = rollover + net + budget = 0 + (-100) + 50 = -50
        // Since balance is negative, available returns the negative balance
        assert_eq!(cs.available(), dec!(-50));
    }

    #[test]
    fn test_category_sum_available_includes_rollover() {
        let cs = CategorySum {
            category: "Savings".to_string(),
            rollover: dec!(200),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: Some(dec!(50)),
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: dec!(100),
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // balance = rollover + net + budget = 200 + 0 + 50 = 250
        // obligations = 100
        // available = max(0, 250 - 100) = 150
        assert_eq!(cs.available(), dec!(150));
    }

    #[test]
    fn test_category_sum_needed_with_scheduled() {
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: dec!(100),
            budget: Some(dec!(80)),
            avg_12m_spending: None,
            scheduled_due: dec!(50),
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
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
            avg_12m_spending: None,
            scheduled_due: dec!(50),
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.needed(), Decimal::ZERO);
    }

    #[test]
    fn test_category_sum_needed_uses_max_of_due_and_savings() {
        // When both scheduled_due and savings exist, needed is the MAX (not sum)
        // because budgeting for the larger covers both requirements
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: None,
            avg_12m_spending: None,
            scheduled_due: dec!(100),           // uncovered_due = 100
            scheduled_savings_needed: dec!(50), // savings_need = 80
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: dec!(30),
            all_cleared: false,
        };
        // needed = max(100, 80) = 100
        // With budget=100: balance=100>=100 (not red), contribution=100>=80 (green)
        assert_eq!(cs.needed(), dec!(100));
    }

    #[test]
    fn test_category_sum_needed_positive_activity_reduces_savings_need() {
        // Positive net activity reduces the budget needed for savings
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: Decimal::ZERO,
            inflow: dec!(80),
            outflow: dec!(30), // net = 50
            budget: None,
            avg_12m_spending: None,
            scheduled_due: dec!(100), // uncovered_due = (100 - 50) = 50
            scheduled_savings_needed: dec!(50), // savings_need = 80
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: dec!(30),
            all_cleared: false,
        };
        // needed_for_savings = (80 - 50) = 30
        // needed = max(50, 30) = 50
        // With budget=50: balance=100>=100 (not red), contribution=100>=80 (green)
        assert_eq!(cs.needed(), dec!(50));
    }

    #[test]
    fn test_category_sum_needed_negative_activity_increases_savings_need() {
        // Bug fix: negative net activity should INCREASE needed to compensate
        // because status check uses budget + net, not just budget
        let cs = CategorySum {
            category: "Insurance".to_string(),
            rollover: dec!(100), // Previous month's savings
            inflow: Decimal::ZERO,
            outflow: dec!(50), // Spent $50 this month, net = -50
            budget: None,
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: dec!(100), // Need to save $100 this month
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // Without fix: needed = 100 (not accounting for -50 net)
        // With fix: needed_for_savings = 100 - (-50) = 150
        // needed = max(0, 150) = 150
        // With budget=150: contribution = 150 + (-50) = 100 >= 100 (green)
        assert_eq!(cs.needed(), dec!(150));

        // Verify the fix: budgeting the needed amount should make status green
        let cs_with_budget = CategorySum {
            budget: Some(dec!(150)),
            ..cs.clone()
        };
        assert_eq!(cs_with_budget.obligation_status(), ObligationStatus::Green);
    }

    #[test]
    fn test_category_sum_needed_rollover_does_not_reduce_savings() {
        // Bug fix: rollover should NOT reduce needed for scheduled_savings_needed
        // because scheduled_savings_needed already accounts for accumulated savings
        let cs = CategorySum {
            category: "Insurance".to_string(),
            rollover: dec!(100), // Previous month's savings
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: None, // User hasn't budgeted this month yet
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: dec!(110), // Catch-up rate already accounts for rollover
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // needed should be 110 (the full savings requirement), not 10 (110 - 100)
        assert_eq!(cs.needed(), dec!(110));
    }

    #[test]
    fn test_category_sum_needed_rollover_can_cover_scheduled_due() {
        // Rollover CAN cover scheduled_due (immediate payments)
        let cs = CategorySum {
            category: "Bills".to_string(),
            rollover: dec!(100),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: None,
            avg_12m_spending: None,
            scheduled_due: dec!(50),            // Payment due this month
            scheduled_savings_needed: dec!(80), // Savings for future payment
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // Rollover covers scheduled_due (50), but needed still shows savings_needed (80)
        assert_eq!(cs.needed(), dec!(80));
    }

    #[test]
    fn test_obligation_status_yellow_when_no_budget_for_savings() {
        // Even with rollover, status should be yellow if user hasn't budgeted for savings
        let cs = CategorySum {
            category: "Insurance".to_string(),
            rollover: dec!(100),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: None, // No budget set
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: dec!(110),
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // Status should be yellow because savings_contribution (0) < savings_need (110)
        assert_eq!(cs.obligation_status(), ObligationStatus::Yellow);
    }

    #[test]
    fn test_obligation_status_green_when_budget_covers_savings() {
        let cs = CategorySum {
            category: "Insurance".to_string(),
            rollover: dec!(100),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: Some(dec!(110)), // Budget covers savings need
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: dec!(110),
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        assert_eq!(cs.obligation_status(), ObligationStatus::Green);
    }

    #[test]
    fn test_obligation_status_red_when_cant_cover_due() {
        let cs = CategorySum {
            category: "Bills".to_string(),
            rollover: dec!(30),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: Some(dec!(20)),
            avg_12m_spending: None,
            scheduled_due: dec!(100), // Payment due this month
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // balance = 30 + 0 + 20 = 50 < scheduled_due (100)
        assert_eq!(cs.obligation_status(), ObligationStatus::Red);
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
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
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
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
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
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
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
            avg_12m_spending: None,
            scheduled_due: dec!(10),
            scheduled_savings_needed: dec!(20),
            scheduled_savings_accumulated: dec!(40),
            target_needed: dec!(30),
            all_cleared: true,
        };
        let sum2 = CategorySum {
            category: "Transport".to_string(),
            rollover: dec!(50),
            inflow: dec!(25),
            outflow: dec!(15),
            budget: Some(dec!(100)),
            avg_12m_spending: None,
            scheduled_due: dec!(5),
            scheduled_savings_needed: dec!(10),
            scheduled_savings_accumulated: dec!(20),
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
        assert_eq!(result.scheduled_savings_accumulated, dec!(60));
        assert!(!result.all_cleared);
    }

    #[test]
    fn test_calculate_cleared_accounts_all_cleared() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-20")
                .amount(dec!(-30))
                .cleared(true)
                .build(),
        ];
        let accounts = vec!["Checking".to_string()];
        let result = calculate_cleared_accounts(&transactions, &accounts, None);
        assert!(result.contains("Checking"));
    }

    #[test]
    fn test_calculate_cleared_accounts_some_uncleared() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-20")
                .amount(dec!(-30))
                .cleared(false)
                .build(),
        ];
        let accounts = vec!["Checking".to_string()];
        let result = calculate_cleared_accounts(&transactions, &accounts, None);
        assert!(!result.contains("Checking"));
    }

    #[test]
    fn test_calculate_cleared_accounts_approved_transaction() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
        ];
        let accounts = vec!["Checking".to_string()];
        let result = calculate_cleared_accounts(&transactions, &accounts, None);
        assert!(result.contains("Checking"));
    }

    #[test]
    fn test_calculate_cleared_accounts_no_transactions() {
        let transactions: Vec<Transaction> = vec![];
        let accounts = vec!["Checking".to_string()];
        let result = calculate_cleared_accounts(&transactions, &accounts, None);
        assert!(!result.contains("Checking"));
    }

    #[test]
    fn test_calculate_cleared_accounts_respects_budget_start_date() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2024-12-15")
                .amount(dec!(-50))
                .cleared(false)
                .build(),
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-20")
                .amount(dec!(-30))
                .cleared(true)
                .build(),
        ];
        let accounts = vec!["Checking".to_string()];
        let result = calculate_cleared_accounts(&transactions, &accounts, Some("2025-01-01"));
        assert!(result.contains("Checking"));
    }

    #[test]
    fn test_calculate_cleared_accounts_multiple_accounts() {
        let transactions = vec![
            TestTransaction::new()
                .account("Checking")
                .date("2025-01-15")
                .amount(dec!(-50))
                .cleared(true)
                .build(),
            TestTransaction::new()
                .account("Savings")
                .date("2025-01-20")
                .amount(dec!(-30))
                .cleared(false)
                .build(),
        ];
        let accounts = vec!["Checking".to_string(), "Savings".to_string()];
        let result = calculate_cleared_accounts(&transactions, &accounts, None);
        assert!(result.contains("Checking"));
        assert!(!result.contains("Savings"));
    }

    #[test]
    fn test_stats_independent_of_folded_headers() {
        let transactions = vec![
            tx("Checking", "2025-01-10", "Groceries", dec!(-100)),
            tx("Checking", "2025-01-15", "Restaurants", dec!(-50)),
            tx("Checking", "2025-01-20", "Transport", dec!(-30)),
        ];

        let category_order = vec![
            "=Food".to_string(),
            "Groceries".to_string(),
            "Restaurants".to_string(),
            "=Other".to_string(),
            "Transport".to_string(),
        ];

        let mut budget = BudgetView::new(
            &transactions,
            &[],
            category_order,
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );
        budget.go_to_month("2025-01", &transactions, &[]);

        let stats_before: Decimal = budget.all_category_sums.iter().map(|cs| cs.net()).sum();

        budget.toggle_fold("Food", &transactions, &[]);

        let stats_after: Decimal = budget.all_category_sums.iter().map(|cs| cs.net()).sum();

        assert_eq!(stats_before, stats_after);
        assert_eq!(stats_after, dec!(-180));
    }

    #[test]
    fn test_refresh_data_preserves_ui_state() {
        let transactions = vec![
            tx("Bank", "2025-01-15", "Groceries", dec!(-50)),
            tx("Bank", "2025-01-20", "Transport", dec!(-30)),
            tx("Bank", "2025-02-10", "Groceries", dec!(-60)),
        ];

        let category_order = vec![
            "=Food".to_string(),
            "Groceries".to_string(),
            "=Other".to_string(),
            "Transport".to_string(),
        ];

        let mut budget = BudgetView::new(
            &transactions,
            &[],
            category_order.clone(),
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        budget.go_to_month("2025-01", &transactions, &[]);
        budget.table_state.select(Some(2));
        budget.toggle_fold("Food", &transactions, &[]);

        let selected_before = budget.table_state.selected();
        let folded_before = budget.folded_headers.clone();
        let month_before = budget.selected_month().to_string();

        budget.refresh_data(
            &transactions,
            &[],
            category_order,
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        assert_eq!(budget.selected_month(), month_before);
        assert_eq!(budget.folded_headers, folded_before);
        assert!(budget.table_state.selected().is_some());
        let selected_after = budget.table_state.selected().unwrap();
        assert!(
            selected_after <= budget.items.len().saturating_sub(1),
            "Selected row should be clamped to valid range"
        );
        if budget.items.len() > 2 {
            assert_eq!(
                budget.table_state.selected(),
                selected_before,
                "Selected row should be preserved when items count allows"
            );
        }
    }

    #[test]
    fn test_update_filter_preserves_selection_when_clearing() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-01-20", "Transport", dec!(-30)),
            tx("Checking", "2025-01-25", "Utilities", dec!(-100)),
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

        // Find the index of Transport in items (categories are sorted by spending)
        let transport_idx = budget
            .items
            .iter()
            .position(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport"))
            .unwrap();

        // Select Transport
        budget.table_state.select(Some(transport_idx));
        let selected_before = budget.table_state.selected();

        // Apply a filter that includes Transport
        budget.filter.activate();
        budget.filter.input.text = "Transport".to_string();
        budget.update_filter();

        // Clear the filter
        budget.filter.deactivate();
        budget.update_filter();

        // Selection should be preserved
        assert_eq!(budget.table_state.selected(), selected_before);
    }

    #[test]
    fn test_set_budget_updates_items_and_all_category_sums() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-01-20", "Transport", dec!(-30)),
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

        budget.go_to_month("2025-01", &transactions, &[]);

        let item_budget_before = budget
            .items
            .iter()
            .find_map(|item| match item {
                BudgetItem::Category(cs) if cs.category == "Food" => Some(cs.budget),
                _ => None,
            })
            .flatten();

        let all_sums_budget_before = budget
            .all_category_sums
            .iter()
            .find(|cs| cs.category == "Food")
            .and_then(|cs| cs.budget);

        assert_eq!(item_budget_before, None);
        assert_eq!(all_sums_budget_before, None);

        budget.set_budget("Food", dec!(200), &transactions, &[]);

        let item_budget_after = budget
            .items
            .iter()
            .find_map(|item| match item {
                BudgetItem::Category(cs) if cs.category == "Food" => Some(cs.budget),
                _ => None,
            })
            .flatten();

        let all_sums_budget_after = budget
            .all_category_sums
            .iter()
            .find(|cs| cs.category == "Food")
            .and_then(|cs| cs.budget);

        assert_eq!(
            item_budget_after,
            Some(dec!(200)),
            "items should be updated"
        );
        assert_eq!(
            all_sums_budget_after,
            Some(dec!(200)),
            "all_category_sums should be updated for stats row"
        );
    }

    #[test]
    fn test_clear_budget_updates_items_and_all_category_sums() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-50))];

        let mut budgets = HashMap::new();
        let mut month_budgets = HashMap::new();
        month_budgets.insert("Food".to_string(), dec!(200));
        budgets.insert("2025-01".to_string(), month_budgets);

        let mut budget = BudgetView::new(
            &transactions,
            &[],
            vec![],
            budgets,
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        budget.go_to_month("2025-01", &transactions, &[]);

        let item_budget_before = budget
            .items
            .iter()
            .find_map(|item| match item {
                BudgetItem::Category(cs) if cs.category == "Food" => Some(cs.budget),
                _ => None,
            })
            .flatten();

        let all_sums_budget_before = budget
            .all_category_sums
            .iter()
            .find(|cs| cs.category == "Food")
            .and_then(|cs| cs.budget);

        assert_eq!(item_budget_before, Some(dec!(200)));
        assert_eq!(all_sums_budget_before, Some(dec!(200)));

        budget.clear_budget("Food", &transactions, &[]);

        let item_budget_after = budget
            .items
            .iter()
            .find_map(|item| match item {
                BudgetItem::Category(cs) if cs.category == "Food" => Some(cs.budget),
                _ => None,
            })
            .flatten();

        let all_sums_budget_after = budget
            .all_category_sums
            .iter()
            .find(|cs| cs.category == "Food")
            .and_then(|cs| cs.budget);

        assert_eq!(item_budget_after, None, "items should be cleared");
        assert_eq!(
            all_sums_budget_after, None,
            "all_category_sums should be cleared for stats row"
        );
    }

    #[test]
    fn test_assigned_last_month_uses_calendar_month() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Food", dec!(-50)),
            tx("Checking", "2025-03-15", "Food", dec!(-30)),
        ];

        let mut all_budgets = HashMap::new();
        let mut feb_budgets = HashMap::new();
        feb_budgets.insert("Food".to_string(), dec!(200));
        feb_budgets.insert("Transport".to_string(), dec!(100));
        all_budgets.insert("2025-02".to_string(), feb_budgets);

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

        budget.go_to_month("2025-03", &transactions, &[]);
        assert_eq!(budget.selected_month(), "2025-03");

        let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::AssignedLastMonth);

        assert_eq!(assignments.len(), 2);
        assert!(
            assignments
                .iter()
                .any(|(cat, amt)| cat == "Food" && *amt == dec!(200))
        );
        assert!(
            assignments
                .iter()
                .any(|(cat, amt)| cat == "Transport" && *amt == dec!(100))
        );
    }

    #[test]
    fn test_assigned_last_month_returns_empty_for_invalid_month() {
        let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-50))];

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

        let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::AssignedLastMonth);
        assert!(assignments.is_empty());
    }

    #[test]
    fn test_move_down_past_folded_header() {
        let transactions = vec![
            tx("Bank", "2025-01-10", "Cat1", dec!(-10)),
            tx("Bank", "2025-01-11", "Groceries", dec!(-50)),
            tx("Bank", "2025-01-12", "Restaurants", dec!(-30)),
        ];

        let category_order = vec![
            "Cat1".to_string(),
            "=Food".to_string(),
            "Groceries".to_string(),
            "Restaurants".to_string(),
        ];

        let mut budget = BudgetView::new(
            &transactions,
            &[],
            category_order,
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec!["Food".to_string()],
            vec![],
            vec![],
            None,
        );

        budget.go_to_month("2025-01", &transactions, &[]);
        budget.table_state.select(Some(0));

        assert_eq!(
            budget.category_order,
            vec!["Cat1", "=Food", "Groceries", "Restaurants"]
        );

        budget.move_down(&transactions, &[]);

        assert_eq!(
            budget.category_order,
            vec!["=Food", "Groceries", "Restaurants", "Cat1"]
        );
    }

    #[test]
    fn test_move_up_past_unfolded_header_still_swaps() {
        let transactions = vec![
            tx("Bank", "2025-01-10", "Cat1", dec!(-10)),
            tx("Bank", "2025-01-11", "Cat2", dec!(-20)),
            tx("Bank", "2025-01-12", "Groceries", dec!(-50)),
        ];

        let category_order = vec![
            "=Food".to_string(),
            "Groceries".to_string(),
            "=Other".to_string(),
            "Cat1".to_string(),
            "Cat2".to_string(),
        ];

        let mut budget = BudgetView::new(
            &transactions,
            &[],
            category_order,
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec!["Food".to_string()],
            vec![],
            vec![],
            None,
        );

        budget.go_to_month("2025-01", &transactions, &[]);
        budget.table_state.select(Some(2));

        assert_eq!(
            budget.category_order,
            vec!["=Food", "Groceries", "=Other", "Cat1", "Cat2"]
        );

        budget.move_up(&transactions, &[]);

        assert_eq!(
            budget.category_order,
            vec!["=Food", "Groceries", "Cat1", "=Other", "Cat2"]
        );
    }

    #[test]
    fn test_move_down_past_unfolded_header_still_swaps() {
        let transactions = vec![
            tx("Bank", "2025-01-10", "Cat1", dec!(-10)),
            tx("Bank", "2025-01-11", "Groceries", dec!(-50)),
        ];

        let category_order = vec![
            "Cat1".to_string(),
            "=Food".to_string(),
            "Groceries".to_string(),
        ];

        let mut budget = BudgetView::new(
            &transactions,
            &[],
            category_order,
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        budget.go_to_month("2025-01", &transactions, &[]);
        budget.table_state.select(Some(0));

        budget.move_down(&transactions, &[]);

        assert_eq!(budget.category_order, vec!["=Food", "Cat1", "Groceries"]);
    }

    #[test]
    fn test_categories_under_header_returns_categories_in_order() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Groceries", dec!(-50)),
            tx("Checking", "2025-01-20", "Restaurants", dec!(-30)),
        ];
        let category_order = vec![
            "=Food".to_string(),
            "Groceries".to_string(),
            "Restaurants".to_string(),
            "=Transport".to_string(),
            "Gas".to_string(),
        ];

        let budget = BudgetView::new(
            &transactions,
            &[],
            category_order,
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        let cats = budget.categories_under_header("Food");
        assert_eq!(cats, vec!["Groceries", "Restaurants"]);

        let cats = budget.categories_under_header("Transport");
        assert_eq!(cats, vec!["Gas"]);
    }

    #[test]
    fn test_categories_under_header_excludes_hidden_and_ignored() {
        let transactions = vec![
            tx("Checking", "2025-01-15", "Groceries", dec!(-50)),
            tx("Checking", "2025-01-20", "Restaurants", dec!(-30)),
            tx("Checking", "2025-01-25", "Alcohol", dec!(-20)),
        ];
        let category_order = vec![
            "=Food".to_string(),
            "Groceries".to_string(),
            "Restaurants".to_string(),
            "Alcohol".to_string(),
        ];

        let budget = BudgetView::new(
            &transactions,
            &[],
            category_order,
            HashMap::new(),
            vec!["Restaurants".to_string()], // hidden
            vec!["Alcohol".to_string()],     // ignored
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        let cats = budget.categories_under_header("Food");
        assert_eq!(cats, vec!["Groceries"]);
    }

    #[test]
    fn test_categories_under_header_empty_for_unknown_header() {
        let transactions = vec![tx("Checking", "2025-01-15", "Groceries", dec!(-50))];
        let category_order = vec!["=Food".to_string(), "Groceries".to_string()];

        let budget = BudgetView::new(
            &transactions,
            &[],
            category_order,
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );

        let cats = budget.categories_under_header("Unknown");
        assert!(cats.is_empty());
    }

    // Integration tests for obligation budget calculations
    // These test the fix for the issue where budgeting towards obligations in future months
    // would incorrectly show the budgeted amount as available instead of reserving it.

    #[test]
    fn test_available_zero_when_budget_equals_obligation() {
        // When you budget exactly what's needed for an obligation, available should be 0
        let cs = CategorySum {
            category: "Insurance".to_string(),
            rollover: Decimal::ZERO,
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: Some(dec!(100)),
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: dec!(100),
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // balance = 0 + 0 + 100 = 100
        // obligations = 0 + 100 + 0 + 0 = 100
        // available = 100 - 100 = 0
        assert_eq!(cs.available(), Decimal::ZERO);
    }

    #[test]
    fn test_available_with_accumulated_savings_reserved() {
        // When you have rollover from previous months' budgeting toward an obligation,
        // that rollover should be reserved (not shown as available)
        let cs = CategorySum {
            category: "Insurance".to_string(),
            rollover: dec!(600), // Saved from previous months
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: Some(dec!(100)), // This month's budget
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: dec!(100), // Monthly savings rate needed
            scheduled_savings_accumulated: dec!(600), // Rollover reserved for obligation
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // balance = 600 + 0 + 100 = 700
        // obligations = 0 + 100 + 600 + 0 = 700
        // available = 700 - 700 = 0
        assert_eq!(cs.available(), Decimal::ZERO);
    }

    #[test]
    fn test_available_with_excess_beyond_obligation() {
        // When you have more balance than obligations, the excess should be available
        let cs = CategorySum {
            category: "Insurance".to_string(),
            rollover: dec!(600),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: Some(dec!(200)), // Budget more than needed
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: dec!(100),
            scheduled_savings_accumulated: dec!(600),
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // balance = 600 + 0 + 200 = 800
        // obligations = 0 + 100 + 600 + 0 = 700
        // available = 800 - 700 = 100
        assert_eq!(cs.available(), dec!(100));
    }

    #[test]
    fn test_obligations_includes_all_components() {
        // Obligations should include scheduled_due + scheduled_savings_needed +
        // scheduled_savings_accumulated + target_needed
        let cs = CategorySum {
            category: "Test".to_string(),
            rollover: dec!(1000),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: Some(dec!(100)),
            avg_12m_spending: None,
            scheduled_due: dec!(50),             // Payment due this month
            scheduled_savings_needed: dec!(100), // Monthly savings rate
            scheduled_savings_accumulated: dec!(400), // Accumulated savings reserved
            target_needed: dec!(25),             // Target savings
            all_cleared: false,
        };
        // obligations = 50 + 100 + 400 + 25 = 575
        assert_eq!(cs.obligations(), dec!(575));
        // balance = 1000 + 0 + 100 = 1100
        // available = 1100 - 575 = 525
        assert_eq!(cs.available(), dec!(525));
    }

    #[test]
    fn test_no_accumulated_when_no_obligation() {
        // When there's no scheduled obligation, accumulated should be 0
        // and rollover should be fully available
        let cs = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(200),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: Some(dec!(300)),
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // balance = 200 + 0 + 300 = 500
        // obligations = 0
        // available = 500
        assert_eq!(cs.available(), dec!(500));
    }

    #[test]
    fn test_accumulated_capped_at_obligation_total() {
        // The accumulated amount should only be as much as needed for the obligation
        // If you have more rollover than the total obligation, only the needed amount
        // is reserved in scheduled_savings_accumulated
        //
        // Example: $1200 yearly payment due in 6 months
        // - You've saved $700 (rollover)
        // - Obligation total = $1200
        // - accumulated should be capped at remaining = $1200 - 0 = $1200
        // But if calculation passes accumulated_savings = $700 to the function,
        // it will cap at min(700, 1200) = $700
        let cs = CategorySum {
            category: "Insurance".to_string(),
            rollover: dec!(700),
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: Some(dec!(100)),
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: dec!(83.33), // (1200 - 700) / 6 months
            scheduled_savings_accumulated: dec!(700), // All rollover is for the obligation
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };
        // balance = 700 + 0 + 100 = 800
        // obligations = 0 + 83.33 + 700 + 0 = 783.33
        // available = 800 - 783.33 = 16.67
        assert_eq!(cs.available(), dec!(16.67));
    }

    #[test]
    fn test_format_decimal_compact_positive() {
        assert_eq!(format_decimal_compact(dec!(1200)), "   +1200");
        assert_eq!(format_decimal_compact(dec!(0)), "      +0");
        assert_eq!(format_decimal_compact(dec!(50)), "     +50");
        assert_eq!(format_decimal_compact(dec!(999999)), " +999999");
    }

    #[test]
    fn test_format_decimal_compact_negative() {
        assert_eq!(format_decimal_compact(dec!(-500)), "    -500");
        assert_eq!(format_decimal_compact(dec!(-1)), "      -1");
        assert_eq!(format_decimal_compact(dec!(-123456)), " -123456");
    }

    #[test]
    fn test_format_decimal_compact_rounds() {
        assert_eq!(format_decimal_compact(dec!(1200.75)), "   +1201");
        assert_eq!(format_decimal_compact(dec!(-500.25)), "    -500");
        assert_eq!(format_decimal_compact(dec!(0.49)), "      +0");
    }

    #[test]
    fn test_format_decimal_compact_fixed_width() {
        // All outputs should be the same width (8 chars)
        let values = [
            dec!(0),
            dec!(1),
            dec!(-1),
            dec!(100),
            dec!(-999),
            dec!(12345),
            dec!(-99999),
        ];
        for v in values {
            assert_eq!(
                format_decimal_compact(v).len(),
                8,
                "Width mismatch for value {}",
                v
            );
        }
    }

    #[test]
    fn test_format_decimal_compact_no_commas() {
        let result = format_decimal_compact(dec!(1000000));
        assert!(
            !result.contains(','),
            "Should not contain comma: {}",
            result
        );
    }

    #[test]
    fn test_total_available_excludes_inflow_categories() {
        let normal_cs = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(0),
            inflow: dec!(0),
            outflow: dec!(0),
            budget: Some(dec!(500)),
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
            avg_12m_spending: None,
        };
        let inflow_cs = CategorySum {
            category: "Salary".to_string(),
            rollover: dec!(0),
            inflow: dec!(3000),
            outflow: dec!(0),
            budget: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
            avg_12m_spending: None,
        };

        let inflow_categories: Vec<String> = vec!["Salary".to_string()];
        let category_sums = vec![normal_cs, inflow_cs];

        let mut total_available = Decimal::ZERO;
        for cs in &category_sums {
            if !inflow_categories.contains(&cs.category) {
                let avail = cs.available();
                if avail > Decimal::ZERO {
                    total_available += avail;
                }
            }
        }

        // Food: balance = 500, obligations = 0, available = 500
        assert_eq!(total_available, dec!(500));
    }

    #[test]
    fn test_total_available_ignores_negative() {
        // outflow is positive (amount spent), net = 0 - 200 = -200
        let overspent = CategorySum {
            category: "Entertainment".to_string(),
            rollover: dec!(0),
            inflow: dec!(0),
            outflow: dec!(200),
            budget: Some(dec!(100)),
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
            avg_12m_spending: None,
        };

        let inflow_categories: Vec<String> = vec![];
        let category_sums = vec![overspent];

        let mut total_available = Decimal::ZERO;
        for cs in &category_sums {
            if !inflow_categories.contains(&cs.category) {
                let avail = cs.available();
                if avail > Decimal::ZERO {
                    total_available += avail;
                }
            }
        }

        // balance = 0 + (-200) + 100 = -100, available = -100 (negative), skipped
        assert_eq!(total_available, Decimal::ZERO);
    }

    #[test]
    fn test_total_available_sums_multiple_categories() {
        let cs1 = CategorySum {
            category: "Food".to_string(),
            rollover: dec!(0),
            inflow: dec!(0),
            outflow: dec!(50),
            budget: Some(dec!(300)),
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
            avg_12m_spending: None,
        };
        let cs2 = CategorySum {
            category: "Transport".to_string(),
            rollover: dec!(100),
            inflow: dec!(0),
            outflow: dec!(0),
            budget: Some(dec!(200)),
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
            avg_12m_spending: None,
        };

        let inflow_categories: Vec<String> = vec![];
        let category_sums = vec![cs1, cs2];

        let mut total_available = Decimal::ZERO;
        for cs in &category_sums {
            if !inflow_categories.contains(&cs.category) {
                let avail = cs.available();
                if avail > Decimal::ZERO {
                    total_available += avail;
                }
            }
        }

        // Food: balance = 250, available = 250
        // Transport: balance = 300, available = 300
        assert_eq!(total_available, dec!(550));
    }

    #[test]
    fn test_total_available_excludes_obligations() {
        // available() subtracts obligations from balance
        let cs = CategorySum {
            category: "Rent".to_string(),
            rollover: dec!(0),
            inflow: dec!(0),
            outflow: dec!(0),
            budget: Some(dec!(1000)),
            scheduled_due: dec!(800),
            scheduled_savings_needed: Decimal::ZERO,
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
            avg_12m_spending: None,
        };

        let inflow_categories: Vec<String> = vec![];
        let category_sums = vec![cs];

        let mut total_available = Decimal::ZERO;
        for cs in &category_sums {
            if !inflow_categories.contains(&cs.category) {
                let avail = cs.available();
                if avail > Decimal::ZERO {
                    total_available += avail;
                }
            }
        }

        // balance = 1000, obligations = 800, available = max(0, 1000 - 800) = 200
        assert_eq!(total_available, dec!(200));
    }

    #[test]
    fn test_free_buffer_calculation() {
        // free_buffer = net_worth - total_available
        let net_worth = dec!(50000);
        let total_available = dec!(15000);
        let free_buffer = net_worth - total_available;
        assert_eq!(free_buffer, dec!(35000));
    }

    #[test]
    fn test_free_buffer_negative_net_worth() {
        let net_worth = dec!(-5000);
        let total_available = dec!(0);
        let free_buffer = net_worth - total_available;
        assert_eq!(free_buffer, dec!(-5000));
    }

    #[test]
    fn test_free_buffer_all_allocated() {
        // When everything is allocated, free_buffer is zero
        let net_worth = dec!(10000);
        let total_available = dec!(10000);
        let free_buffer = net_worth - total_available;
        assert_eq!(free_buffer, dec!(0));
    }

    #[test]
    fn test_bar_fractions_clamped() {
        let target = dec!(100000);
        let net_worth = dec!(150000);
        let total_available = dec!(50000);
        let free_buffer = net_worth - total_available;

        let net_worth_fraction = (net_worth / target).min(Decimal::ONE).max(Decimal::ZERO);
        let free_fraction = (free_buffer / target).min(Decimal::ONE).max(Decimal::ZERO);

        assert_eq!(net_worth_fraction, Decimal::ONE);
        assert_eq!(free_fraction, Decimal::ONE);
    }

    #[test]
    fn test_bar_fractions_zero_target() {
        let target = Decimal::ZERO;
        let net_worth_fraction = if target > Decimal::ZERO {
            (dec!(50000) / target).min(Decimal::ONE).max(Decimal::ZERO)
        } else {
            Decimal::ZERO
        };
        assert_eq!(net_worth_fraction, Decimal::ZERO);
    }

    #[test]
    fn test_bar_fractions_negative_net_worth() {
        let target = dec!(100000);
        let net_worth = dec!(-5000);
        let total_available = Decimal::ZERO;
        let free_buffer = net_worth - total_available;

        let net_worth_fraction = (net_worth / target).min(Decimal::ONE).max(Decimal::ZERO);
        let free_fraction = (free_buffer / target).min(Decimal::ONE).max(Decimal::ZERO);

        assert_eq!(net_worth_fraction, Decimal::ZERO);
        assert_eq!(free_fraction, Decimal::ZERO);
    }

    #[test]
    fn test_bar_cell_calculation() {
        let bar_width: usize = 30;
        let bar_dec = Decimal::new(bar_width as i64, 0);

        let net_worth_fraction = dec!(0.5);
        let free_fraction = dec!(0.3);

        let net_worth_cells = (net_worth_fraction * bar_dec)
            .to_usize()
            .unwrap_or(0)
            .min(bar_width);
        let free_cells = (free_fraction * bar_dec)
            .to_usize()
            .unwrap_or(0)
            .min(bar_width);
        let allocated_cells = net_worth_cells.saturating_sub(free_cells);
        let empty_cells = bar_width.saturating_sub(net_worth_cells);

        assert_eq!(net_worth_cells, 15);
        assert_eq!(free_cells, 9);
        assert_eq!(allocated_cells, 6);
        assert_eq!(empty_cells, 15);
        assert_eq!(free_cells + allocated_cells + empty_cells, bar_width);
    }

    #[test]
    fn test_bar_cell_calculation_nothing_allocated() {
        // No budgeted categories -> all fill is free buffer
        let bar_width: usize = 30;
        let bar_dec = Decimal::new(bar_width as i64, 0);

        let net_worth_fraction = dec!(0.6);
        let free_fraction = dec!(0.6);

        let net_worth_cells = (net_worth_fraction * bar_dec)
            .to_usize()
            .unwrap_or(0)
            .min(bar_width);
        let free_cells = (free_fraction * bar_dec)
            .to_usize()
            .unwrap_or(0)
            .min(bar_width);
        let allocated_cells = net_worth_cells.saturating_sub(free_cells);
        let empty_cells = bar_width.saturating_sub(net_worth_cells);

        assert_eq!(net_worth_cells, 18);
        assert_eq!(free_cells, 18);
        assert_eq!(allocated_cells, 0);
        assert_eq!(empty_cells, 12);
        assert_eq!(free_cells + allocated_cells + empty_cells, bar_width);
    }

    #[test]
    fn test_bar_cell_calculation_fully_allocated() {
        // All net worth is allocated -> free = 0, all fill is yellow
        let bar_width: usize = 30;
        let bar_dec = Decimal::new(bar_width as i64, 0);

        let net_worth_fraction = dec!(0.4);
        let free_fraction = Decimal::ZERO;

        let net_worth_cells = (net_worth_fraction * bar_dec)
            .to_usize()
            .unwrap_or(0)
            .min(bar_width);
        let free_cells = (free_fraction * bar_dec)
            .to_usize()
            .unwrap_or(0)
            .min(bar_width);
        let allocated_cells = net_worth_cells.saturating_sub(free_cells);
        let empty_cells = bar_width.saturating_sub(net_worth_cells);

        assert_eq!(net_worth_cells, 12);
        assert_eq!(free_cells, 0);
        assert_eq!(allocated_cells, 12);
        assert_eq!(empty_cells, 18);
        assert_eq!(free_cells + allocated_cells + empty_cells, bar_width);
    }

    #[test]
    fn test_bar_cell_calculation_over_target() {
        // Net worth exceeds target -> full bar
        let bar_width: usize = 30;
        let bar_dec = Decimal::new(bar_width as i64, 0);

        let net_worth_fraction = Decimal::ONE;
        let free_fraction = Decimal::ONE;

        let net_worth_cells = (net_worth_fraction * bar_dec)
            .to_usize()
            .unwrap_or(0)
            .min(bar_width);
        let free_cells = (free_fraction * bar_dec)
            .to_usize()
            .unwrap_or(0)
            .min(bar_width);
        let allocated_cells = net_worth_cells.saturating_sub(free_cells);
        let empty_cells = bar_width.saturating_sub(net_worth_cells);

        assert_eq!(net_worth_cells, 30);
        assert_eq!(free_cells, 30);
        assert_eq!(allocated_cells, 0);
        assert_eq!(empty_cells, 0);
        assert_eq!(free_cells + allocated_cells + empty_cells, bar_width);
    }

    // ---- calculate_net_worth tests ----

    /// Helper to build a transaction with specific id, account, date, and balance.
    fn nw_tx(id: &str, account: &str, date: &str, balance: Decimal) -> Transaction {
        TestTransaction::new()
            .id(id)
            .account(account)
            .date(date)
            .balance(balance)
            .build()
    }

    #[test]
    fn test_net_worth_single_account_single_transaction() {
        let txs = vec![nw_tx("1", "Checking", "2025-01-15", dec!(10000))];
        let archived = vec![];
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(10000));
    }

    #[test]
    fn test_net_worth_single_account_multiple_dates() {
        // DESC order: latest first
        let txs = vec![
            nw_tx("3", "Checking", "2025-01-20", dec!(8000)),
            nw_tx("2", "Checking", "2025-01-15", dec!(9000)),
            nw_tx("1", "Checking", "2025-01-10", dec!(10000)),
        ];
        let archived = vec![];
        // Should use the latest date's balance (8000 from Jan 20)
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(8000));
    }

    #[test]
    fn test_net_worth_same_date_keeps_first_encountered() {
        // This is the critical bug fix test: with >= it would pick the last
        // same-date tx (lowest id, earliest of day). With > it keeps the first
        // (highest id, latest of day).
        // DESC order: highest id first for same date
        let txs = vec![
            nw_tx("tx_003", "Checking", "2025-01-15", dec!(55000)), // salary received
            nw_tx("tx_002", "Checking", "2025-01-15", dec!(5000)),  // before salary
            nw_tx("tx_001", "Checking", "2025-01-15", dec!(10000)), // after purchase return
        ];
        let archived = vec![];
        // Should use tx_003's balance (55000) — first encountered, highest id
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(55000));
    }

    #[test]
    fn test_net_worth_same_date_multiple_accounts() {
        // Each account should independently keep its first same-date tx
        let txs = vec![
            nw_tx("c3", "Checking", "2025-01-15", dec!(50000)),
            nw_tx("c2", "Checking", "2025-01-15", dec!(5000)),
            nw_tx("s2", "Savings", "2025-01-15", dec!(20000)),
            nw_tx("s1", "Savings", "2025-01-15", dec!(15000)),
        ];
        let archived = vec![];
        // Checking: 50000 (c3), Savings: 20000 (s2)
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(70000));
    }

    #[test]
    fn test_net_worth_multiple_accounts() {
        let txs = vec![
            nw_tx("3", "Checking", "2025-01-20", dec!(30000)),
            nw_tx("2", "Savings", "2025-01-15", dec!(20000)),
            nw_tx("1", "Credit Card", "2025-01-10", dec!(-5000)),
        ];
        let archived = vec![];
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(45000));
    }

    #[test]
    fn test_net_worth_excludes_archived() {
        let txs = vec![
            nw_tx("2", "Checking", "2025-01-15", dec!(30000)),
            nw_tx("1", "Old Account", "2025-01-10", dec!(10000)),
        ];
        let archived = vec!["Old Account".to_string()];
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(30000));
    }

    #[test]
    fn test_net_worth_excludes_future_transactions() {
        let txs = vec![
            nw_tx("3", "Checking", "2025-02-15", dec!(25000)), // February tx
            nw_tx("2", "Checking", "2025-01-15", dec!(30000)), // January tx
            nw_tx("1", "Checking", "2025-01-01", dec!(28000)), // Earlier January
        ];
        let archived = vec![];
        // For January, should exclude Feb tx and use Jan 15 balance
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(30000));
        // For February, should include Feb tx
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-02"), dec!(25000));
    }

    #[test]
    fn test_net_worth_uses_prior_month_balance_when_no_current_month_tx() {
        // Account has no transactions in February, so January balance carries forward
        let txs = vec![nw_tx("1", "Checking", "2025-01-15", dec!(30000))];
        let archived = vec![];
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(30000));
        // Feb: same balance since no newer transactions exist
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-02"), dec!(30000));
    }

    #[test]
    fn test_net_worth_no_transactions() {
        let txs: Vec<Transaction> = vec![];
        let archived = vec![];
        assert_eq!(
            calculate_net_worth(&txs, &archived, "2025-01"),
            Decimal::ZERO
        );
    }

    #[test]
    fn test_net_worth_all_accounts_archived() {
        let txs = vec![nw_tx("1", "Checking", "2025-01-15", dec!(30000))];
        let archived = vec!["Checking".to_string()];
        assert_eq!(
            calculate_net_worth(&txs, &archived, "2025-01"),
            Decimal::ZERO
        );
    }

    #[test]
    fn test_net_worth_account_only_has_future_transactions() {
        // Account B only has transactions in Feb, so it doesn't appear in January
        let txs = vec![
            nw_tx("2", "Account B", "2025-02-10", dec!(-40000)),
            nw_tx("1", "Account A", "2025-01-15", dec!(50000)),
        ];
        let archived = vec![];
        // January: only Account A
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(50000));
        // February: Account A (50000, carried forward) + Account B (-40000)
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-02"), dec!(10000));
    }

    #[test]
    fn test_net_worth_change_between_months() {
        let txs = vec![
            nw_tx("4", "Checking", "2025-02-15", dec!(28000)),
            nw_tx("3", "Credit Card", "2025-02-10", dec!(-3000)),
            nw_tx("2", "Checking", "2025-01-15", dec!(30000)),
            nw_tx("1", "Credit Card", "2025-01-10", dec!(-1000)),
        ];
        let archived = vec![];
        let jan_nw = calculate_net_worth(&txs, &archived, "2025-01");
        let feb_nw = calculate_net_worth(&txs, &archived, "2025-02");
        assert_eq!(jan_nw, dec!(29000)); // 30000 + (-1000)
        assert_eq!(feb_nw, dec!(25000)); // 28000 + (-3000)
        assert_eq!(feb_nw - jan_nw, dec!(-4000));
    }

    #[test]
    fn test_net_worth_change_same_date_salary_and_purchase() {
        // Simulates: salary deposited and rent paid on same day
        // With the >= bug, this would pick rent balance instead of salary
        let txs = vec![
            // February: salary + rent on same day
            nw_tx("tx_102", "Checking", "2025-02-01", dec!(55000)), // after salary
            nw_tx("tx_101", "Checking", "2025-02-01", dec!(5000)),  // after rent
            // January: end of month balance
            nw_tx("tx_001", "Checking", "2025-01-31", dec!(20000)),
        ];
        let archived = vec![];
        let jan_nw = calculate_net_worth(&txs, &archived, "2025-01");
        let feb_nw = calculate_net_worth(&txs, &archived, "2025-02");
        assert_eq!(jan_nw, dec!(20000));
        assert_eq!(feb_nw, dec!(55000)); // Should use first encountered (tx_102)
        assert_eq!(feb_nw - jan_nw, dec!(35000)); // Positive change
    }

    #[test]
    fn test_net_worth_negative_balances_credit_cards() {
        let txs = vec![
            nw_tx("4", "Checking", "2025-01-20", dec!(50000)),
            nw_tx("3", "Credit Card A", "2025-01-18", dec!(-15000)),
            nw_tx("2", "Credit Card B", "2025-01-15", dec!(-3000)),
            nw_tx("1", "Savings", "2025-01-10", dec!(25000)),
        ];
        let archived = vec![];
        assert_eq!(
            calculate_net_worth(&txs, &archived, "2025-01"),
            dec!(57000) // 50000 - 15000 - 3000 + 25000
        );
    }

    #[test]
    fn test_net_worth_month_boundary_last_day() {
        // Transaction on last day of month should be included
        let txs = vec![
            nw_tx("2", "Checking", "2025-01-31", dec!(40000)),
            nw_tx("1", "Checking", "2025-01-01", dec!(35000)),
        ];
        let archived = vec![];
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(40000));
    }

    #[test]
    fn test_net_worth_month_boundary_first_of_next_excluded() {
        // Transaction on first of next month should NOT be included
        let txs = vec![
            nw_tx("2", "Checking", "2025-02-01", dec!(38000)),
            nw_tx("1", "Checking", "2025-01-15", dec!(40000)),
        ];
        let archived = vec![];
        // January should use Jan 15 balance, not Feb 1
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(40000));
    }

    #[test]
    fn test_net_worth_many_same_date_transactions() {
        // 5 transactions on same date, different balances
        // In DESC id order, highest id first
        let txs = vec![
            nw_tx("e", "Checking", "2025-01-15", dec!(1000)), // last tx of day
            nw_tx("d", "Checking", "2025-01-15", dec!(2000)),
            nw_tx("c", "Checking", "2025-01-15", dec!(500)),
            nw_tx("b", "Checking", "2025-01-15", dec!(3000)),
            nw_tx("a", "Checking", "2025-01-15", dec!(4000)), // first tx of day
        ];
        let archived = vec![];
        // Should keep the first encountered: "e" with balance 1000
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(1000));
    }

    #[test]
    fn test_net_worth_mixed_same_date_and_different_dates() {
        // Same-date transactions mixed with a later date
        let txs = vec![
            nw_tx("d", "Checking", "2025-01-20", dec!(7000)), // later date wins
            nw_tx("c", "Checking", "2025-01-15", dec!(9000)),
            nw_tx("b", "Checking", "2025-01-15", dec!(5000)),
            nw_tx("a", "Checking", "2025-01-10", dec!(10000)),
        ];
        let archived = vec![];
        // Latest date is Jan 20 with balance 7000
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(7000));
    }

    #[test]
    fn test_net_worth_far_future_month() {
        // Looking at a month far in the future — should use latest known balance
        let txs = vec![nw_tx("1", "Checking", "2025-01-15", dec!(30000))];
        let archived = vec![];
        assert_eq!(calculate_net_worth(&txs, &archived, "2030-12"), dec!(30000));
    }

    #[test]
    fn test_net_worth_month_before_any_transactions() {
        // Looking at a month before any transactions exist
        let txs = vec![nw_tx("1", "Checking", "2025-06-15", dec!(30000))];
        let archived = vec![];
        assert_eq!(
            calculate_net_worth(&txs, &archived, "2025-01"),
            Decimal::ZERO
        );
    }

    #[test]
    fn test_net_worth_change_new_account_appears() {
        // New credit card account only has transactions starting in February
        let txs = vec![
            nw_tx("4", "Checking", "2025-02-15", dec!(48000)),
            nw_tx("3", "Credit Card", "2025-02-10", dec!(-42000)),
            nw_tx("2", "Checking", "2025-01-15", dec!(50000)),
            // No credit card transactions in January
        ];
        let archived = vec![];
        let jan_nw = calculate_net_worth(&txs, &archived, "2025-01");
        let feb_nw = calculate_net_worth(&txs, &archived, "2025-02");
        assert_eq!(jan_nw, dec!(50000)); // Only checking
        assert_eq!(feb_nw, dec!(6000)); // 48000 + (-42000)
        // Large change because new account appeared with negative balance
        assert_eq!(feb_nw - jan_nw, dec!(-44000));
    }

    #[test]
    fn test_net_worth_december_to_january_year_boundary() {
        let txs = vec![
            nw_tx("2", "Checking", "2026-01-15", dec!(28000)),
            nw_tx("1", "Checking", "2025-12-15", dec!(30000)),
        ];
        let archived = vec![];
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-12"), dec!(30000));
        assert_eq!(calculate_net_worth(&txs, &archived, "2026-01"), dec!(28000));
    }

    // ---- next_month adjustment tests ----

    /// Helper to build a next_month-flagged transaction.
    fn nw_tx_next_month(
        id: &str,
        account: &str,
        date: &str,
        amount: Decimal,
        balance: Decimal,
    ) -> Transaction {
        TestTransaction::new()
            .id(id)
            .account(account)
            .date(date)
            .amount(amount)
            .balance(balance)
            .next_month(true)
            .build()
    }

    #[test]
    fn test_net_worth_next_month_salary_excluded_from_current_month() {
        // Salary (+50000) on Jan 30 flagged next_month: should NOT count in January
        let txs = vec![
            // Jan 30: salary received (next_month), balance now 60000
            nw_tx_next_month("3", "Checking", "2025-01-30", dec!(50000), dec!(60000)),
            // Jan 15: before salary, balance 10000
            nw_tx("2", "Checking", "2025-01-15", dec!(10000)),
            // Jan 1: start, balance 8000
            nw_tx("1", "Checking", "2025-01-01", dec!(8000)),
        ];
        let archived = vec![];
        // Raw last balance: 60000 (from Jan 30, the salary tx)
        // next_month adjustment: -50000 (remove salary from Jan)
        // Adjusted: 60000 - 50000 = 10000
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(10000));
    }

    #[test]
    fn test_net_worth_next_month_does_not_affect_receiving_month() {
        // January salary flagged next_month: should NOT be double-subtracted from February
        let txs = vec![
            nw_tx("4", "Checking", "2025-02-15", dec!(55000)),
            // Jan 30 salary (next_month) - included in running balance for Feb
            nw_tx_next_month("3", "Checking", "2025-01-30", dec!(50000), dec!(60000)),
            nw_tx("2", "Checking", "2025-01-15", dec!(10000)),
        ];
        let archived = vec![];
        // February: raw 55000, no next_month txs in Feb → 55000
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-02"), dec!(55000));
        // January: raw 60000, next_month adj 50000 → 10000
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(10000));
        // Change: 55000 - 10000 = +45000 (makes sense: salary arrived in Feb's budget)
        let change = calculate_net_worth(&txs, &archived, "2025-02")
            - calculate_net_worth(&txs, &archived, "2025-01");
        assert_eq!(change, dec!(45000));
    }

    #[test]
    fn test_net_worth_next_month_multiple_transactions() {
        // Multiple next_month transactions in January
        let txs = vec![
            nw_tx_next_month("3", "Checking", "2025-01-30", dec!(5300), dec!(66185)),
            nw_tx_next_month("2", "Checking", "2025-01-30", dec!(47460), dec!(60885)),
            nw_tx_next_month("1", "Checking", "2025-01-30", dec!(-1000), dec!(13425)),
        ];
        let archived = vec![];
        // Raw last balance: 66185 (first encountered, highest id)
        // next_month adjustment: 5300 + 47460 + (-1000) = 51760
        // Adjusted: 66185 - 51760 = 14425
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(14425));
    }

    #[test]
    fn test_net_worth_next_month_only_adjusts_same_month() {
        // next_month tx in January should NOT affect February's calculation
        let txs = vec![
            nw_tx("3", "Checking", "2025-02-10", dec!(20000)),
            nw_tx_next_month("2", "Checking", "2025-01-30", dec!(50000), dec!(60000)),
            nw_tx("1", "Checking", "2025-01-01", dec!(10000)),
        ];
        let archived = vec![];
        // Feb: raw 20000, no next_month in Feb → 20000
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-02"), dec!(20000));
    }

    #[test]
    fn test_net_worth_next_month_with_multiple_accounts() {
        // next_month only on one account, other accounts unaffected
        let txs = vec![
            nw_tx("4", "Savings", "2025-01-15", dec!(25000)),
            nw_tx_next_month("3", "Checking", "2025-01-30", dec!(50000), dec!(60000)),
            nw_tx("2", "Checking", "2025-01-15", dec!(10000)),
        ];
        let archived = vec![];
        // Checking: raw 60000, next_month adj 50000 → 10000
        // Savings: 25000 (no next_month)
        // Total: 35000
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(35000));
    }

    #[test]
    fn test_net_worth_next_month_archived_accounts_excluded() {
        // next_month tx on archived account should not be counted or adjusted
        let txs = vec![
            nw_tx_next_month("2", "Old Account", "2025-01-30", dec!(50000), dec!(60000)),
            nw_tx("1", "Checking", "2025-01-15", dec!(10000)),
        ];
        let archived = vec!["Old Account".to_string()];
        // Only Checking: 10000, Old Account is archived (excluded entirely)
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(10000));
    }

    // ---- timestamp format tests (T00:00:00Z suffix) ----

    #[test]
    fn test_net_worth_handles_timestamp_suffix() {
        // Dates with T00:00:00Z suffix (as stored by Spiir import)
        let txs = vec![
            nw_tx("2", "Checking", "2025-01-15T00:00:00Z", dec!(30000)),
            nw_tx("1", "Checking", "2025-01-01T00:00:00Z", dec!(28000)),
        ];
        let archived = vec![];
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(30000));
    }

    #[test]
    fn test_net_worth_31st_with_timestamp_not_excluded() {
        // Transaction on 31st with T suffix must NOT be excluded from that month
        // This was a bug: "2025-12-31T00:00:00Z" > "2025-12-31" in string comparison
        let txs = vec![
            nw_tx("2", "Checking", "2025-12-31T00:00:00Z", dec!(50000)),
            nw_tx("1", "Checking", "2025-12-15T00:00:00Z", dec!(48000)),
        ];
        let archived = vec![];
        // December should include the Dec 31 transaction
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-12"), dec!(50000));
    }

    #[test]
    fn test_net_worth_31st_excluded_from_next_month_boundary() {
        // Dec 31 transaction should be in December, not excluded to January
        let txs = vec![
            nw_tx("3", "Checking", "2026-01-15T00:00:00Z", dec!(45000)),
            nw_tx("2", "Checking", "2025-12-31T00:00:00Z", dec!(50000)),
            nw_tx("1", "Checking", "2025-12-01T00:00:00Z", dec!(48000)),
        ];
        let archived = vec![];
        // Dec: should use Dec 31 balance (50000)
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-12"), dec!(50000));
        // Jan: should use Jan 15 balance (45000)
        assert_eq!(calculate_net_worth(&txs, &archived, "2026-01"), dec!(45000));
    }

    #[test]
    fn test_net_worth_next_month_with_timestamp_dates() {
        // Combine timestamp format with next_month adjustment
        let txs = vec![
            nw_tx_next_month(
                "2",
                "Checking",
                "2025-01-30T00:00:00Z",
                dec!(50000),
                dec!(60000),
            ),
            nw_tx("1", "Checking", "2025-01-01T00:00:00Z", dec!(10000)),
        ];
        let archived = vec![];
        // Raw: 60000, next_month adj: 50000, adjusted: 10000
        assert_eq!(calculate_net_worth(&txs, &archived, "2025-01"), dec!(10000));
    }

    #[test]
    fn test_net_worth_realistic_salary_scenario() {
        // Realistic scenario matching user's data:
        // Salary received end of January, flagged next_month
        // Spending through February reduces balance
        let txs = vec![
            // Feb: spending brings balance down
            nw_tx("6", "Checking", "2025-02-24T00:00:00Z", dec!(19748)),
            nw_tx("5", "Budget", "2025-02-02T00:00:00Z", dec!(17500)),
            // Jan: salary at end of month (next_month)
            nw_tx_next_month(
                "4",
                "Checking",
                "2025-01-30T00:00:00Z",
                dec!(47460),
                dec!(60885),
            ),
            nw_tx_next_month(
                "3",
                "Checking",
                "2025-01-30T00:00:00Z",
                dec!(5300),
                dec!(66185),
            ),
            nw_tx_next_month(
                "2",
                "Checking",
                "2025-01-30T00:00:00Z",
                dec!(-1000),
                dec!(13425),
            ),
            nw_tx("1", "Budget", "2025-01-22T00:00:00Z", dec!(16750)),
        ];
        let archived = vec![];

        // January:
        // Checking raw last: 66185 (highest id "4" → wait, "4" has 60885, "3" has 66185)
        // Actually: DESC id order: "6","5","4","3","2","1"
        // For Checking in Jan: "4" (Jan 30, 60885) seen first, then "3" (Jan 30, 66185)
        // same date → keeps first (id "4", balance 60885)... wait no.
        // "4" > "3" in string comparison, so "4" is seen first (higher id in DESC)
        // "3" has same date, > is false, so "4" stays.
        // But wait - we also have "2" with same date (Jan 30).
        // Checking for Jan: id "4" balance 60885 is first, id "3" same date → no overwrite,
        // id "2" same date → no overwrite. So Checking = 60885.
        // Budget: "1" (Jan 22, 16750)
        // Raw: 60885 + 16750 = 77635
        // next_month adj: 47460 + 5300 + (-1000) = 51760
        // Adjusted: 77635 - 51760 = 25875
        let jan_nw = calculate_net_worth(&txs, &archived, "2025-01");
        assert_eq!(jan_nw, dec!(25875));

        // February:
        // Checking: "6" (Feb 24, 19748)
        // Budget: "5" (Feb 02, 17500)
        // Raw: 19748 + 17500 = 37248, no next_month in Feb
        let feb_nw = calculate_net_worth(&txs, &archived, "2025-02");
        assert_eq!(feb_nw, dec!(37248));

        // Change is reasonable: +11373
        assert_eq!(feb_nw - jan_nw, dec!(11373));
    }
}
