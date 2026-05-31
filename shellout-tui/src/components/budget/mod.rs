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
use crate::models::{Account, CategoryTarget, ScheduledTransaction, Transaction};
use crate::navigation::{DEFAULT_VIEWPORT, ListNavigable, adjust_table_offset};
use crate::state::AppState;

// Re-export shared types from shellout-core
pub use shellout_core::models::{CategorySum, ObligationStatus};

use calculations::extract_month;
pub use calculations::{
    AMOUNT_COLUMN_WIDTH, DEFAULT_VISIBLE_MONTHS, MONTH_TAB_WIDTH, activity_style,
    build_budget_items, build_months_list, calculate_cleared_accounts, calculate_cleared_months,
    current_month, format_amount, is_auto_generated_header, is_future_month, previous_month,
    render_category_row, render_header_row,
};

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
    /// Current per-account balances (net-worth anchors); refreshed on
    /// construction and on data refresh.
    accounts: Vec<Account>,
}

/// Calculates budget-adjusted net worth for a given month.
///
/// Each non-archived account's current balance (the bank/Synci anchor) is rolled
/// back to the end of `month` by subtracting the amounts of its transactions
/// dated after `month_end`. Only accounts with at least one transaction on/before
/// `month_end` are counted (so an account contributes nothing before its first
/// transaction). Finally, amounts of `next_month` transactions dated in this
/// month are subtracted: they are part of the running balance but belong to the
/// next month's budget.
///
/// This is order-independent — pure sums, with no assumption about the order in
/// which same-day transactions hit the account.
fn calculate_net_worth(
    accounts: &[Account],
    transactions: &[Transaction],
    archived: &[String],
    month: &str,
) -> Decimal {
    let month_end = format!("{}-31", month);
    let mut accounts_with_tx_le: HashSet<&str> = HashSet::new();
    let mut sum_after: HashMap<&str, Decimal> = HashMap::new();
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
            accounts_with_tx_le.insert(t.account_name.as_str());
        } else {
            *sum_after
                .entry(t.account_name.as_str())
                .or_insert(Decimal::ZERO) += t.amount;
        }
        // Subtract amounts of next_month transactions in THIS month.
        // These are included in the running balance but belong to the next month's
        // budget. extract_month gets "YYYY-MM" from the date string.
        if t.next_month && extract_month(&t.date) == month {
            next_month_adjustment += t.amount;
        }
    }
    let raw: Decimal = accounts
        .iter()
        .filter(|a| !archived.contains(&a.name) && accounts_with_tx_le.contains(a.name.as_str()))
        .map(|a| {
            a.balance
                - sum_after
                    .get(a.name.as_str())
                    .copied()
                    .unwrap_or(Decimal::ZERO)
        })
        .sum();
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

/// Aggregated monthly totals shared by the header stats line and the table footer.
struct BudgetTotals {
    budget: Decimal,
    income: Decimal,
    activity: Decimal,
    footer_obligations: Decimal,
    footer_available: Decimal,
}

impl BudgetView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        transactions: &[Transaction],
        archived: &[String],
        accounts: &[Account],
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

        let net_worth = calculate_net_worth(accounts, transactions, archived, selected_month);
        let prev_net_worth = previous_month(selected_month)
            .as_deref()
            .map(|pm| calculate_net_worth(accounts, transactions, archived, pm))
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
            accounts: accounts.to_vec(),
        }
    }

    /// Refreshes the data-derived state (months, budgets, schedules, targets)
    /// while leaving the category-list state (`category_order`, `hidden_`/
    /// `ignored_`/`inflow_categories`, `folded_headers`) untouched, since the
    /// BudgetView is the sole owner of those.
    #[allow(clippy::too_many_arguments)]
    pub fn refresh_data(
        &mut self,
        transactions: &[Transaction],
        archived: &[String],
        accounts: &[Account],
        all_budgets: HashMap<String, HashMap<String, Decimal>>,
        schedules: Vec<ScheduledTransaction>,
        targets: Vec<CategoryTarget>,
        budget_start_date: Option<String>,
    ) {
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
        self.all_budgets = all_budgets;
        self.schedules = schedules;
        self.targets = targets;
        self.budget_start_date = budget_start_date;
        self.accounts = accounts.to_vec();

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

        self.net_worth = calculate_net_worth(&self.accounts, transactions, archived, &month);
        self.prev_net_worth = previous_month(&month)
            .as_deref()
            .map(|pm| calculate_net_worth(&self.accounts, transactions, archived, pm))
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

    /// Sums budget, income, activity, obligations, and available across the
    /// non-ignored categories. Inflow categories contribute only to `income`.
    fn compute_totals(&self) -> BudgetTotals {
        let mut totals = BudgetTotals {
            budget: Decimal::ZERO,
            income: Decimal::ZERO,
            activity: Decimal::ZERO,
            footer_obligations: Decimal::ZERO,
            footer_available: Decimal::ZERO,
        };

        for cs in self
            .all_category_sums
            .iter()
            .filter(|cs| !self.ignored_categories.contains(&cs.category))
        {
            if self.inflow_categories.contains(&cs.category) {
                totals.income += cs.net();
            } else {
                if let Some(b) = cs.budget {
                    totals.budget += b;
                }
                totals.activity += cs.net();
                totals.footer_obligations += cs.obligations();
                totals.footer_available += cs.available();
            }
        }

        totals
    }

    /// Renders the month tab bar into `area`, with horizontal scrolling and
    /// left/right arrow indicators when not all months fit.
    fn render_month_tabs(
        &self,
        frame: &mut Frame,
        area: Rect,
        border_style: Style,
        border_type: BorderType,
    ) {
        let inner_width = area.width.saturating_sub(2) as usize; // subtract borders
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
        frame.render_widget(tabs, area);
    }

    /// Renders the header stats line (Net / Budget summary + buffer bar) into `area`.
    /// `full_width` is the full component width used to right-align the buffer bar.
    fn render_stats_line(
        &self,
        frame: &mut Frame,
        area: Rect,
        totals: &BudgetTotals,
        full_width: u16,
    ) {
        let net = totals.income + totals.activity;
        let budget_diff = totals.income - totals.budget;
        let mut stats_spans = vec![
            ratatui::text::Span::raw(" "),
            ratatui::text::Span::styled("Net: ", Style::new()),
            ratatui::text::Span::styled(
                format!("{:.2}", totals.income),
                Style::new().fg(Color::Green),
            ),
            ratatui::text::Span::styled(
                if totals.activity < Decimal::ZERO {
                    " - "
                } else {
                    " + "
                },
                Style::new(),
            ),
            ratatui::text::Span::styled(
                format!("{:.2}", totals.activity.abs()),
                activity_style(totals.activity),
            ),
            ratatui::text::Span::styled(" = ", Style::new()),
            ratatui::text::Span::styled(format!("{:.2}", net), activity_style(net)),
            ratatui::text::Span::styled(" | Budget: ", Style::new()),
            ratatui::text::Span::styled(format!("{:.2}", totals.budget), Style::new()),
            ratatui::text::Span::styled(
                format!(" ({:.2})", budget_diff),
                activity_style(budget_diff),
            ),
        ];

        self.render_buffer_bar(&mut stats_spans, budget_diff, full_width);

        frame.render_widget(Paragraph::new(Line::from(stats_spans)), area);
    }

    /// Builds the table footer row showing column totals.
    fn build_footer_row(totals: &BudgetTotals) -> Row<'static> {
        let separator_style = Style::new().fg(Color::DarkGray);
        Row::new(vec![
            Cell::from(Text::from(vec![
                Line::from(Span::styled("─".repeat(20), separator_style)),
                Line::from(Span::styled("   Totals", Style::new().bold())),
            ])),
            Cell::from(Text::from(vec![
                Line::from(Span::styled("─".repeat(10), separator_style)),
                Line::from(Span::styled(
                    format_amount(totals.budget),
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
                    format_amount(totals.activity),
                    activity_style(totals.activity).bold(),
                )),
            ])),
            Cell::from(Text::from(vec![
                Line::from(Span::styled("─".repeat(10), separator_style)),
                Line::from(Span::styled(
                    format_amount(totals.footer_obligations),
                    Style::new().bold(),
                )),
            ])),
            Cell::from(Text::from(vec![
                Line::from(Span::styled("─".repeat(10), separator_style)),
                Line::from(Span::styled(
                    format_amount(totals.footer_available),
                    activity_style(totals.footer_available).bold(),
                )),
            ])),
            Cell::from(Text::from(vec![
                Line::from(Span::styled("──", separator_style)),
                Line::from(""),
            ])),
        ])
        .height(2)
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

        self.render_month_tabs(frame, layout[0], border_style, border_type);

        let totals = self.compute_totals();
        self.render_stats_line(frame, layout[1], &totals, area.width);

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

        let footer_row = Self::build_footer_row(&totals);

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
mod tests;
