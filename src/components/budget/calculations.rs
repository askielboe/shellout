use std::collections::{HashMap, HashSet};

use chrono::Datelike;
use ratatui::{
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Cell, Row},
};
use rust_decimal::Decimal;

use crate::models::{CategoryTarget, Recurrence, ScheduledTransaction, Transaction};
use crate::utils::calculate_category_stats;

use super::{
    BudgetItem, CategorySum, MonthStats, ObligationStatus, aggregate_category_sums, header_name,
    is_header_entry,
};

pub const MONTH_TAB_WIDTH: usize = 10;
pub const AMOUNT_COLUMN_WIDTH: u16 = 12;
pub const DEFAULT_VISIBLE_MONTHS: usize = 8;
pub const EMPTY_AMOUNT: &str = "      0.00";
const DASH_CELL: &str = "         -";

/// Result of scheduled savings calculation
#[derive(Debug, PartialEq)]
pub struct ScheduledSavingsResult {
    /// Amount needed to save this month
    pub needed: Decimal,
    /// Accumulated savings already reserved for future scheduled payments
    pub accumulated: Decimal,
}

pub fn format_amount(value: Decimal) -> String {
    let normalized = if value.is_zero() {
        Decimal::ZERO
    } else {
        value
    };
    format!("{:>10.2}", normalized)
}

pub fn activity_style(value: Decimal) -> Style {
    if value == Decimal::ZERO {
        Style::new()
    } else if value < Decimal::ZERO {
        Style::new().fg(Color::Red)
    } else {
        Style::new().fg(Color::Green)
    }
}

pub fn extract_month(date: &str) -> String {
    date.get(0..7).unwrap_or("").to_string()
}

pub fn increment_month(year: i32, month: u32) -> (i32, u32) {
    if month >= 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    }
}

pub fn decrement_month(year: i32, month: u32) -> (i32, u32) {
    if month <= 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    }
}

pub fn previous_month(month: &str) -> Option<String> {
    let (year, m) = parse_month(month)?;
    let (prev_year, prev_month) = decrement_month(year, m);
    Some(format!("{}-{:02}", prev_year, prev_month))
}

pub fn parse_month(m: &str) -> Option<(i32, u32)> {
    let parts: Vec<&str> = m.split('-').collect();
    if parts.len() >= 2 {
        Some((parts[0].parse().ok()?, parts[1].parse().ok()?))
    } else {
        None
    }
}

pub fn current_month() -> String {
    let now = chrono::Local::now();
    format!("{}-{:02}", now.year(), now.month())
}

pub fn generate_future_months(from_month: &str, count: usize) -> Vec<String> {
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

pub fn build_months_list(
    transactions: &[Transaction],
    archived: &[String],
    budget_start_date: Option<&str>,
) -> Vec<String> {
    let cur_month = current_month();

    let mut months: Vec<String> = transactions
        .iter()
        .filter(|t| !archived.contains(&t.account_name))
        .filter(|t| budget_start_date.is_none_or(|start| t.date.as_str() >= start))
        .map(|t| extract_month(&t.date))
        .collect();
    months.push(cur_month.clone());
    months.sort();
    months.dedup();

    let latest_month = months.last().cloned().unwrap_or(cur_month);
    let future_months = generate_future_months(&latest_month, 12);
    months.extend(future_months);
    months.dedup();

    months
}

pub fn is_future_month(month: &str, current: &str) -> bool {
    month > current
}

pub fn calculate_cleared_months(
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
            if !t.cleared {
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

pub fn calculate_cleared_accounts(
    transactions: &[Transaction],
    account_names: &[String],
    budget_start_date: Option<&str>,
) -> HashSet<String> {
    let mut cleared = HashSet::new();
    for account_name in account_names {
        let mut has_transactions = false;
        let mut all_cleared = true;
        for t in transactions {
            if t.account_name != *account_name {
                continue;
            }
            if !t.is_on_or_after(budget_start_date) {
                continue;
            }
            has_transactions = true;
            if !t.cleared {
                all_cleared = false;
                break;
            }
        }
        if has_transactions && all_cleared {
            cleared.insert(account_name.clone());
        }
    }
    cleared
}

pub fn calculate_month_stats(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    ignored_categories: &[String],
    inflow_categories: &[String],
    budget_start_date: Option<&str>,
) -> MonthStats {
    let mut total_inflow = Decimal::ZERO;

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
        if t.amount > Decimal::ZERO && inflow_categories.contains(&category.to_string()) {
            total_inflow += t.amount;
        }
    }

    MonthStats {
        total_inflow,
        total_needed: Decimal::ZERO,
        total_overspent: Decimal::ZERO,
        total_rollover: Decimal::ZERO,
        overbudget_rollover: Decimal::ZERO,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn calculate_complete_stats(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    ignored_categories: &[String],
    inflow_categories: &[String],
    items: &[BudgetItem],
    total_overspent: Decimal,
    total_rollover: Decimal,
    overbudget_rollover: Decimal,
    budget_start_date: Option<&str>,
) -> MonthStats {
    let mut stats = calculate_month_stats(
        transactions,
        month,
        archived,
        ignored_categories,
        inflow_categories,
        budget_start_date,
    );
    stats.total_overspent = total_overspent;
    stats.total_rollover = total_rollover;
    stats.overbudget_rollover = overbudget_rollover;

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

fn calculate_scheduled_due(
    schedules: &[ScheduledTransaction],
    category: &str,
    month: &str,
) -> Decimal {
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
    viewing_month: &str,
    accumulated_savings: Decimal,
    today_month: &str,
) -> ScheduledSavingsResult {
    // Historical months don't need savings calculations - they're in the past
    if viewing_month < today_month {
        return ScheduledSavingsResult {
            needed: Decimal::ZERO,
            accumulated: Decimal::ZERO,
        };
    }

    let mut total_needed = Decimal::ZERO;
    let mut total_obligation = Decimal::ZERO;

    for schedule in schedules {
        if schedule.category != category || schedule.amount >= Decimal::ZERO {
            continue;
        }

        let amount_needed = schedule.amount.abs();
        let schedule_month = schedule.next_date.get(0..7).unwrap_or("");

        // Skip if due this month (handled by scheduled_due)
        if viewing_month == schedule_month {
            continue;
        }

        // Once recurrence: spread remaining over months until due
        if schedule.recurrence == Recurrence::Once {
            if viewing_month >= schedule_month {
                continue;
            }
            let months_until_due = months_between(viewing_month, schedule_month);
            if months_until_due < 1 {
                continue;
            }
            // Track total obligation before subtracting accumulated
            total_obligation += amount_needed;
            let remaining = (amount_needed - accumulated_savings).max(Decimal::ZERO);
            let months_to_spread = months_until_due + 1;
            total_needed += (remaining / Decimal::from(months_to_spread)).round_dp(2);
            continue;
        }

        // Past due date - use steady state for recurring
        if viewing_month > schedule_month {
            // Steady state: no accumulated savings to track, just monthly rate
            total_needed +=
                (amount_needed * schedule.recurrence.occurrences_per_month()).round_dp(2);
            continue;
        }

        // Monthly or faster recurrence - no savings needed between payments
        if schedule.recurrence.occurrences_per_month() >= Decimal::ONE {
            continue;
        }

        // Future month before due date - spread remaining over months until due
        let months_until_due = months_between(viewing_month, schedule_month);
        if months_until_due < 1 {
            continue;
        }
        // Track total obligation before subtracting accumulated
        total_obligation += amount_needed;
        let remaining = (amount_needed - accumulated_savings).max(Decimal::ZERO);
        total_needed += (remaining / Decimal::from(months_until_due)).round_dp(2);
    }

    // The accumulated amount is the portion of accumulated_savings that's reserved
    // for future scheduled payments (capped at the total obligation)
    let accumulated_reserved = accumulated_savings.min(total_obligation).max(Decimal::ZERO);

    ScheduledSavingsResult {
        needed: total_needed.round_dp(2),
        accumulated: accumulated_reserved.round_dp(2),
    }
}

pub fn months_between(from: &str, to: &str) -> i32 {
    let Some((from_year, from_month)) = parse_month(from) else {
        return 0;
    };
    let Some((to_year, to_month)) = parse_month(to) else {
        return 0;
    };

    (to_year - from_year) * 12 + (to_month as i32 - from_month as i32)
}

fn calculate_target_needed(
    targets: &[CategoryTarget],
    category: &str,
    current_month: &str,
) -> Decimal {
    let Some(target) = targets.iter().find(|t| t.category_name == category) else {
        return Decimal::ZERO;
    };

    // Handle recurring targets
    if let Some(recurrence) = target.recurrence {
        // Check if we're past the end date (if set)
        let target_month = target.target_date.get(0..7).unwrap_or("");
        if !target_month.is_empty() && months_between(current_month, target_month) < 0 {
            return Decimal::ZERO;
        }

        // For recurring targets, calculate monthly amount based on frequency
        let monthly_amount = target.target_amount * recurrence.occurrences_per_month();
        return monthly_amount.round_dp(2);
    }

    // One-time target logic (existing behavior)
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
pub struct CategoryTotals {
    pub inflow: Decimal,
    pub outflow: Decimal,
    pub all_cleared: bool,
    pub has_transactions: bool,
}

impl CategoryTotals {
    pub fn new() -> Self {
        Self {
            all_cleared: true,
            ..Default::default()
        }
    }
}

pub fn calculate_monthly_totals(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    budget_start_date: Option<&str>,
) -> HashMap<String, CategoryTotals> {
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
        if archived.contains(&t.account_name)
            || t.effective_month() != month
            || !t.is_on_or_after(budget_start_date)
        {
            continue;
        }
        let category = t.display_category().to_string();
        let totals = category_map.entry(category).or_default();
        if t.amount >= Decimal::ZERO {
            totals.inflow += t.amount;
        } else {
            totals.outflow += t.amount.abs();
        }
        totals.has_transactions = true;
        if !t.cleared {
            totals.all_cleared = false;
        }
    }

    category_map
}

struct CategorySumsContext<'a> {
    month: &'a str,
    budgets: &'a HashMap<String, Decimal>,
    transactions: &'a [Transaction],
    archived: &'a [String],
    budget_start_date: Option<&'a str>,
    rollovers: &'a HashMap<String, Decimal>,
    schedules: &'a [ScheduledTransaction],
    targets: &'a [CategoryTarget],
    today_month: &'a str,
}

fn create_category_sums(
    category_map: HashMap<String, CategoryTotals>,
    ctx: &CategorySumsContext<'_>,
) -> Vec<CategorySum> {
    category_map
        .into_iter()
        .map(|(category, totals)| {
            let budget = ctx.budgets.get(&category).copied();
            let stats = calculate_category_stats(
                ctx.transactions,
                &category,
                ctx.archived,
                ctx.budget_start_date,
            );
            let avg_12m_spending = if stats.avg_12_months > Decimal::ZERO {
                Some(stats.avg_12_months)
            } else {
                None
            };
            let rollover = ctx
                .rollovers
                .get(&category)
                .copied()
                .unwrap_or(Decimal::ZERO);
            let scheduled_due = calculate_scheduled_due(ctx.schedules, &category, ctx.month);
            let net = totals.inflow - totals.outflow;
            let accumulated_savings = (rollover + net).max(Decimal::ZERO);
            let savings_result = calculate_scheduled_savings_needed(
                ctx.schedules,
                &category,
                ctx.month,
                accumulated_savings,
                ctx.today_month,
            );
            let target_needed = calculate_target_needed(ctx.targets, &category, ctx.month);
            let all_cleared = !totals.has_transactions || totals.all_cleared;
            CategorySum {
                budget,
                avg_12m_spending,
                category,
                rollover,
                inflow: totals.inflow,
                outflow: totals.outflow,
                scheduled_due,
                scheduled_savings_needed: savings_result.needed,
                scheduled_savings_accumulated: savings_result.accumulated,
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

pub fn is_auto_generated_header(name: &str) -> bool {
    name == "Hidden" || name == "Ignored"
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
    let (aggregate, worst_status) = if is_folded {
        let sums: Vec<&CategorySum> = special_items
            .iter()
            .filter_map(|item| match item {
                BudgetItem::Category(cs) => Some(cs),
                _ => None,
            })
            .collect();
        if !sums.is_empty() {
            let worst = sums
                .iter()
                .map(|cs| cs.obligation_status())
                .fold(ObligationStatus::Hidden, |acc, s| acc.worst(s));
            (Some(aggregate_category_sums(&sums)), worst)
        } else {
            (None, ObligationStatus::Hidden)
        }
    } else {
        (None, ObligationStatus::Hidden)
    };
    items.push(BudgetItem::Header(
        name.to_string(),
        aggregate,
        worst_status,
    ));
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
    inflow_categories: &[String],
) -> Vec<BudgetItem> {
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

            let (aggregate, worst_status) = if is_folded {
                let mut folded_sums: Vec<&CategorySum> = Vec::new();
                for future_entry in category_order.iter().skip(i + 1) {
                    if is_header_entry(future_entry) {
                        break;
                    }
                    if inflow_categories.contains(future_entry) {
                        continue;
                    }
                    if let Some(sum) = sums.iter().find(|s| &s.category == future_entry)
                        && matches!(
                            get_category_placement(
                                future_entry,
                                hidden_categories,
                                ignored_categories
                            ),
                            CategoryPlacement::Normal
                        )
                    {
                        folded_sums.push(sum);
                    }
                }
                if !folded_sums.is_empty() {
                    let worst = folded_sums
                        .iter()
                        .map(|cs| cs.obligation_status())
                        .fold(ObligationStatus::Hidden, |acc, s| acc.worst(s));
                    (Some(aggregate_category_sums(&folded_sums)), worst)
                } else {
                    (None, ObligationStatus::Hidden)
                }
            } else {
                (None, ObligationStatus::Hidden)
            };

            current_header_folded = is_folded;
            items.push(BudgetItem::Header(name, aggregate, worst_status));
        } else if let Some(sum) = sums.iter().find(|s| &s.category == entry) {
            used_categories.insert(sum.category.clone());
            if current_header_folded {
                continue;
            }
            let item = BudgetItem::Category(sum.clone());
            place_item(
                item,
                &sum.category,
                &mut items,
                &mut ignored_items,
                &mut hidden_items,
            );
        }
    }

    for sum in sums {
        if !used_categories.contains(&sum.category) {
            if current_header_folded {
                continue;
            }
            let category = sum.category.clone();
            place_item(
                BudgetItem::Category(sum),
                &category,
                &mut items,
                &mut ignored_items,
                &mut hidden_items,
            );
        }
    }

    append_special_header("Ignored", ignored_items, folded_headers, &mut items);
    append_special_header("Hidden", hidden_items, folded_headers, &mut items);

    items
}

#[allow(clippy::too_many_arguments)]
pub fn build_budget_items(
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
    inflow_categories: &[String],
    budget_start_date: Option<&str>,
    today_month: &str,
) -> (Vec<BudgetItem>, Vec<CategorySum>, Decimal, Decimal) {
    let mut category_map =
        calculate_monthly_totals(transactions, month, archived, budget_start_date);
    for entry in category_order {
        if !is_header_entry(entry) && !category_map.contains_key(entry) {
            category_map.insert(entry.clone(), CategoryTotals::new());
        }
    }
    let budgets = all_budgets.get(month).cloned().unwrap_or_default();
    let rollover_result = super::rollover::calculate_rollover_for_month(
        transactions,
        archived,
        all_budgets,
        budget_start_date,
        inflow_categories,
        schedules,
        month,
    );
    let ctx = CategorySumsContext {
        month,
        budgets: &budgets,
        transactions,
        archived,
        budget_start_date,
        rollovers: &rollover_result.rollovers,
        schedules,
        targets,
        today_month,
    };
    let mut sums = create_category_sums(category_map, &ctx);
    sort_category_sums(&mut sums, category_order);
    let all_sums = sums.clone();
    let items = build_items_from_sums(
        sums,
        category_order,
        hidden_categories,
        ignored_categories,
        folded_headers,
        inflow_categories,
    );
    (
        items,
        all_sums,
        rollover_result.total_overspent,
        rollover_result.overbudget_rollover,
    )
}

fn format_avg_amount(avg: Option<Decimal>) -> String {
    match avg {
        Some(a) if a != Decimal::ZERO => format_amount(a.abs().ceil()),
        _ => EMPTY_AMOUNT.to_string(),
    }
}

/// Creates a status indicator span based on the obligation status.
/// This is extracted for testability - the color must match the ObligationStatus.
fn status_indicator_span(status: ObligationStatus) -> Span<'static> {
    match status {
        ObligationStatus::Green => Span::styled(" ●", Style::new().fg(Color::Green)),
        ObligationStatus::Yellow => Span::styled(" ●", Style::new().fg(Color::Yellow)),
        ObligationStatus::Red => Span::styled(" ●", Style::new().fg(Color::Red)),
        ObligationStatus::Hidden => Span::raw("  "),
    }
}

pub fn render_category_row(cs: &CategorySum, is_ignored: bool, is_inflow: bool) -> Row<'static> {
    let grey_style = Style::new().fg(Color::DarkGray);

    let activity = cs.net();
    let activity_style_val = if is_ignored {
        grey_style
    } else {
        activity_style(activity)
    };

    let obligations = cs.obligations();
    let available = cs.available();

    let budget_cell = if is_inflow {
        Cell::from(DASH_CELL)
    } else {
        let budget_text = cs
            .budget
            .map(format_amount)
            .unwrap_or_else(|| EMPTY_AMOUNT.to_string());
        let budget_style = if is_ignored { grey_style } else { Style::new() };
        Cell::from(budget_text).style(budget_style)
    };

    let avg_cell = {
        let style = if is_inflow || is_ignored {
            grey_style
        } else {
            Style::new()
        };
        Cell::from(format_avg_amount(cs.avg_12m_spending)).style(style)
    };

    let activity_cell = if is_ignored {
        Cell::from(format_amount(activity)).style(grey_style)
    } else {
        Cell::from(format_amount(activity)).style(activity_style_val)
    };

    let obligations_cell = if is_inflow {
        Cell::from(DASH_CELL)
    } else {
        let number_style = if is_ignored { grey_style } else { Style::new() };
        let status_indicator = if is_ignored {
            Span::styled(" ●", grey_style)
        } else {
            status_indicator_span(cs.obligation_status())
        };
        Cell::from(Line::from(vec![
            Span::styled(format_amount(obligations), number_style),
            status_indicator,
        ]))
    };

    let available_cell = if is_inflow {
        Cell::from(DASH_CELL)
    } else if is_ignored {
        Cell::from(format_amount(available)).style(grey_style)
    } else {
        Cell::from(format_amount(available)).style(activity_style(available))
    };

    let (category_name, category_style) = if is_ignored {
        (cs.category.as_str(), grey_style)
    } else if cs.category.is_empty() {
        ("Uncategorized", Style::new().fg(Color::Red))
    } else {
        (cs.category.as_str(), Style::new())
    };

    let cleared_indicator = if cs.all_cleared { "✓" } else { " " };
    let inflow_indicator = if is_inflow { "↓" } else { " " };

    let status_cell = Cell::from("");

    Row::new(vec![
        Cell::from(format!(
            "{}{} {}",
            cleared_indicator, inflow_indicator, category_name
        ))
        .style(category_style),
        budget_cell,
        avg_cell,
        activity_cell,
        obligations_cell,
        available_cell,
        status_cell,
    ])
}

pub fn render_header_row(
    name: &str,
    aggregate: &Option<CategorySum>,
    worst_status: ObligationStatus,
) -> Row<'static> {
    let indicator = if aggregate.is_some() { "▶" } else { "▼" };
    let header_style = Style::new().bold().fg(Color::Yellow);
    let is_special_header = name == "Ignored" || name == "Hidden";

    if let Some(agg) = aggregate {
        let budget_text = agg.budget.map_or(EMPTY_AMOUNT.to_string(), format_amount);
        let avg_text = format_avg_amount(agg.avg_12m_spending);
        let activity = agg.net();
        let obligations = agg.obligations();
        let available = agg.available();

        let status_indicator = match worst_status {
            ObligationStatus::Hidden => Span::raw("  "),
            ObligationStatus::Green => Span::styled(" ●", Style::new().fg(Color::Green)),
            ObligationStatus::Yellow => Span::styled(" ●", Style::new().fg(Color::Yellow)),
            ObligationStatus::Red => Span::styled(" ●", Style::new().fg(Color::Red)),
        };

        if is_special_header {
            let agg_style = Style::new().bold().fg(Color::DarkGray);
            Row::new(vec![
                Cell::from(format!("{} {} ", indicator, name)).style(header_style),
                Cell::from(budget_text).style(agg_style),
                Cell::from(avg_text).style(agg_style),
                Cell::from(format_amount(activity)).style(agg_style),
                Cell::from(Line::from(vec![
                    Span::styled(format_amount(obligations), agg_style),
                    Span::styled(" ●", agg_style),
                ])),
                Cell::from(format_amount(available)).style(agg_style),
                Cell::from(""),
            ])
        } else {
            Row::new(vec![
                Cell::from(format!("{} {} ", indicator, name)).style(header_style),
                Cell::from(budget_text),
                Cell::from(avg_text),
                Cell::from(format_amount(activity)).style(activity_style(activity)),
                Cell::from(Line::from(vec![
                    Span::raw(format_amount(obligations)),
                    status_indicator,
                ])),
                Cell::from(format_amount(available)).style(activity_style(available)),
                Cell::from(""),
            ])
        }
    } else {
        Row::new(vec![
            Cell::from(format!("{} {} ", indicator, name)).style(header_style),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_format_amount_positive() {
        assert_eq!(format_amount(dec!(123.45)), "    123.45");
    }

    #[test]
    fn test_format_amount_negative() {
        assert_eq!(format_amount(dec!(-123.45)), "   -123.45");
    }

    #[test]
    fn test_format_amount_zero() {
        assert_eq!(format_amount(dec!(0)), "      0.00");
    }

    #[test]
    fn test_format_amount_negative_zero() {
        let negative_zero = dec!(-0.00);
        assert_eq!(format_amount(negative_zero), "      0.00");
    }

    #[test]
    fn test_format_amount_negative_zero_from_arithmetic() {
        let result = dec!(-5.00) + dec!(5.00);
        assert_eq!(format_amount(result), "      0.00");
    }

    fn make_schedule(
        category: &str,
        amount: Decimal,
        recurrence: crate::models::Recurrence,
        next_date: &str,
        created_at: &str,
    ) -> crate::models::ScheduledTransaction {
        crate::models::ScheduledTransaction {
            id: "test".to_string(),
            description: "Test".to_string(),
            category: category.to_string(),
            amount,
            currency: "DKK".to_string(),
            recurrence,
            next_date: next_date.to_string(),
            created_at: created_at.to_string(),
        }
    }

    #[test]
    fn test_scheduled_savings_quarterly_steady_state() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-06-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, dec!(100.00));
    }

    #[test]
    fn test_scheduled_savings_excludes_due_this_month() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-03-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_savings_includes_due_next_month() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-04-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, dec!(300.00));
    }

    #[test]
    fn test_scheduled_savings_catch_up_when_behind() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-05-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, dec!(150.00));
    }

    #[test]
    fn test_scheduled_savings_reduced_when_ahead() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-05-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            dec!(200),
            "2025-03",
        );
        assert_eq!(result.needed, dec!(50.00));
    }

    #[test]
    fn test_scheduled_savings_zero_when_fully_funded() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-05-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            dec!(300),
            "2025-03",
        );
        assert_eq!(result.needed, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_savings_zero_when_over_funded() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-05-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            dec!(500),
            "2025-03",
        );
        assert_eq!(result.needed, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_savings_includes_once_recurrence() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-400),
            Recurrence::Once,
            "2025-06-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, dec!(100));
    }

    #[test]
    fn test_scheduled_savings_once_next_month() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-200),
            Recurrence::Once,
            "2025-02-15",
            "2025-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-01",
            Decimal::ZERO,
            "2025-01",
        );
        assert_eq!(result.needed, dec!(100));
    }

    #[test]
    fn test_scheduled_savings_once_two_months_out() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Once,
            "2025-03-15",
            "2025-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-01",
            Decimal::ZERO,
            "2025-01",
        );
        assert_eq!(result.needed, dec!(100));
    }

    #[test]
    fn test_scheduled_savings_once_due_month_is_zero() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Once,
            "2025-03-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_savings_once_historical_is_zero() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Once,
            "2025-06-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-02",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_savings_excludes_inflows() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Income",
            dec!(1000),
            Recurrence::Monthly(15),
            "2025-04-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Income",
            "2025-03",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_savings_sums_multiple_schedules_catch_up() {
        use crate::models::Recurrence;
        let schedules = vec![
            make_schedule(
                "Bills",
                dec!(-300),
                Recurrence::Quarterly,
                "2025-06-15",
                "2024-01-01",
            ),
            make_schedule(
                "Bills",
                dec!(-1200),
                Recurrence::Yearly,
                "2025-12-15",
                "2024-01-01",
            ),
        ];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, dec!(233.33));
    }

    #[test]
    fn test_scheduled_savings_future_increases_as_payment_approaches() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-06-15",
            "2024-01-01",
        )];
        // Viewing May with payment in June = 1 month to save $300
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-05",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, dec!(300));
    }

    #[test]
    fn test_scheduled_savings_excludes_before_creation() {
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-06-15",
            "2025-02-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-01",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_savings_historical_after_match_before_prev_due() {
        // Bug fix: After matching a transaction, historical months that were part of
        // the completed payment cycle should not contribute to the new cycle.
        // Scenario: Quarterly $300, was due Feb, matched, next_date is now May.
        // Today is March. Viewing January (before the Feb due date) should return 0.
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-05-15", // Next due May (after Feb was matched)
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-01", // Viewing January
            Decimal::ZERO,
            "2025-03", // Today is March (after Feb)
        );
        // January was saving for the Feb payment, which is now complete.
        // January should NOT contribute to the May cycle.
        assert_eq!(result.needed, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_savings_historical_yearly_after_match() {
        // Yearly schedule: was due Jan, matched, next due is Jan next year.
        // Historical months before Jan should return 0.
        use crate::models::Recurrence;
        let schedules = vec![make_schedule(
            "Insurance",
            dec!(-1200),
            Recurrence::Yearly,
            "2026-01-15", // Next due Jan 2026 (after Jan 2025 was matched)
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Insurance",
            "2024-12", // Viewing Dec 2024 (before Jan 2025 payment)
            Decimal::ZERO,
            "2025-02", // Today is Feb 2025
        );
        // Dec 2024 was part of the completed cycle (saving for Jan 2025).
        assert_eq!(result.needed, Decimal::ZERO);
    }

    #[test]
    fn test_yearly_schedule_current_and_future_months() {
        // Yearly insurance payment of 1125.60 due October 2026
        // Today is February 2026
        // months_until_due = 8 (Feb-Sep)
        use crate::models::Recurrence;

        let schedules = vec![make_schedule(
            "Insurance",
            dec!(-1125.60),
            Recurrence::Yearly,
            "2026-10-07",
            "2026-01-15",
        )];

        // Current month (Feb 2026) with no savings yet
        // remaining = 1125.60, months_until_due = 8
        // catch-up = 1125.60 / 8 = 140.70
        let feb_result = calculate_scheduled_savings_needed(
            &schedules,
            "Insurance",
            "2026-02",
            Decimal::ZERO,
            "2026-02",
        );
        assert_eq!(feb_result.needed, dec!(140.70));
        assert_eq!(feb_result.accumulated, Decimal::ZERO);

        // Future month (May 2026) with some accumulated savings
        // remaining = 1125.60 - 400 = 725.60, months_until_due = 5
        // catch-up = 725.60 / 5 = 145.12
        let may_result = calculate_scheduled_savings_needed(
            &schedules,
            "Insurance",
            "2026-05",
            dec!(400),
            "2026-02",
        );
        assert_eq!(may_result.needed, dec!(145.12));
        assert_eq!(may_result.accumulated, dec!(400));

        // Historical months return 0
        let jan_result = calculate_scheduled_savings_needed(
            &schedules,
            "Insurance",
            "2026-01",
            Decimal::ZERO,
            "2026-02",
        );
        assert_eq!(
            jan_result.needed,
            Decimal::ZERO,
            "Historical months return 0"
        );
        assert_eq!(jan_result.accumulated, Decimal::ZERO);
    }

    #[test]
    fn test_decrement_month_middle_of_year() {
        assert_eq!(decrement_month(2025, 6), (2025, 5));
    }

    #[test]
    fn test_decrement_month_january_wraps_to_december() {
        assert_eq!(decrement_month(2025, 1), (2024, 12));
    }

    #[test]
    fn test_previous_month_middle_of_year() {
        assert_eq!(previous_month("2025-06"), Some("2025-05".to_string()));
    }

    #[test]
    fn test_previous_month_january_wraps_to_december() {
        assert_eq!(previous_month("2025-01"), Some("2024-12".to_string()));
    }

    #[test]
    fn test_previous_month_invalid_input() {
        assert_eq!(previous_month("invalid"), None);
        assert_eq!(previous_month(""), None);
    }

    // =========================================================================
    // Integration tests for the full budget calculation flow
    // These tests verify the interaction between rollover, scheduled_savings_needed,
    // needed(), and obligation_status() to catch regressions like double-counting
    // =========================================================================

    use crate::models::Transaction;
    use std::collections::HashMap;

    fn make_transaction(account: &str, date: &str, category: &str, amount: Decimal) -> Transaction {
        Transaction {
            id: format!("{}_{}", date, amount),
            account_name: account.to_string(),
            date: date.to_string(),
            description: "Test".to_string(),
            category_name: category.to_string(),
            user_category: None,
            amount,
            balance: Decimal::ZERO,
            currency: "DKK".to_string(),
            cleared: false,
            next_month: false,
        }
    }

    #[test]
    fn test_integration_steady_state_yearly_schedule() {
        // This test verifies the bug fix: in steady state, needed should show the
        // monthly savings requirement, not be reduced by rollover
        use crate::models::Recurrence;

        let transactions: Vec<Transaction> = vec![];
        let archived: Vec<String> = vec![];
        let category_order = vec!["Insurance".to_string()];
        let hidden_categories: Vec<String> = vec![];
        let ignored_categories: Vec<String> = vec![];
        let inflow_categories: Vec<String> = vec![];
        let folded_headers: Vec<String> = vec![];
        let targets: Vec<CategoryTarget> = vec![];

        // Yearly payment of 1200 due in October
        let schedules = vec![make_schedule(
            "Insurance",
            dec!(-1200),
            Recurrence::Yearly,
            "2026-10-01",
            "2026-01-01",
        )];

        // Budget 100/month in Feb and Mar
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut feb_budgets: HashMap<String, Decimal> = HashMap::new();
        feb_budgets.insert("Insurance".to_string(), dec!(100));
        all_budgets.insert("2026-02".to_string(), feb_budgets);

        let mut mar_budgets: HashMap<String, Decimal> = HashMap::new();
        mar_budgets.insert("Insurance".to_string(), dec!(100));
        all_budgets.insert("2026-03".to_string(), mar_budgets);

        // Check March (today is March, viewing March)
        // Rollover from Feb = 100
        // scheduled_savings_needed should account for accumulated 100
        // remaining = 1200 - 100 = 1100, months_until_due = 7 (Mar->Sep)
        // scheduled_savings_needed = 1100 / 7 ≈ 157.14
        let (items, _all_sums, _, _) = build_budget_items(
            &transactions,
            "2026-03",
            &archived,
            &category_order,
            &all_budgets,
            &hidden_categories,
            &ignored_categories,
            &folded_headers,
            &schedules,
            &targets,
            &inflow_categories,
            None,
            "2026-03",
        );

        let insurance = items
            .iter()
            .find_map(|item| match item {
                super::BudgetItem::Category(cs) if cs.category == "Insurance" => Some(cs),
                _ => None,
            })
            .expect("Insurance category should exist");

        // Verify rollover is 100 (from Feb budget)
        assert_eq!(insurance.rollover, dec!(100), "Rollover should be 100");

        // Key assertion: needed should NOT be reduced by rollover for savings
        // scheduled_savings_needed ≈ 157.14, and needed should equal that
        // (not 157.14 - 100 = 57.14 which was the bug)
        assert!(
            insurance.needed() > dec!(100),
            "needed ({}) should be > 100, not reduced by rollover",
            insurance.needed()
        );

        // The scheduled_savings_needed should be approximately 1100/7 ≈ 157.14
        assert!(
            insurance.scheduled_savings_needed > dec!(150),
            "scheduled_savings_needed ({}) should be ~157",
            insurance.scheduled_savings_needed
        );

        // With budget = 100 in March but needed ≈ 157, status should be Yellow
        // because savings_contribution (100) < savings_need (157)
        assert_eq!(
            insurance.obligation_status(),
            super::ObligationStatus::Yellow,
            "Status should be Yellow when budget (100) < savings_needed (~157)"
        );
    }

    #[test]
    fn test_integration_green_status_when_budget_matches_need() {
        use crate::models::Recurrence;

        let transactions: Vec<Transaction> = vec![];
        let archived: Vec<String> = vec![];
        let category_order = vec!["Insurance".to_string()];
        let hidden_categories: Vec<String> = vec![];
        let ignored_categories: Vec<String> = vec![];
        let inflow_categories: Vec<String> = vec![];
        let folded_headers: Vec<String> = vec![];
        let targets: Vec<CategoryTarget> = vec![];

        // Yearly payment of 1200 due in October (8 months from Feb)
        let schedules = vec![make_schedule(
            "Insurance",
            dec!(-1200),
            Recurrence::Yearly,
            "2026-10-01",
            "2026-01-01",
        )];

        // In Feb, budget exactly what's needed: 1200/8 = 150
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut feb_budgets: HashMap<String, Decimal> = HashMap::new();
        feb_budgets.insert("Insurance".to_string(), dec!(150));
        all_budgets.insert("2026-02".to_string(), feb_budgets);

        let (items, _, _, _) = build_budget_items(
            &transactions,
            "2026-02",
            &archived,
            &category_order,
            &all_budgets,
            &hidden_categories,
            &ignored_categories,
            &folded_headers,
            &schedules,
            &targets,
            &inflow_categories,
            None,
            "2026-02",
        );

        let insurance = items
            .iter()
            .find_map(|item| match item {
                super::BudgetItem::Category(cs) if cs.category == "Insurance" => Some(cs),
                _ => None,
            })
            .expect("Insurance category should exist");

        // With no rollover, scheduled_savings_needed = 1200/8 = 150
        assert_eq!(
            insurance.scheduled_savings_needed,
            dec!(150),
            "scheduled_savings_needed should be 150"
        );

        // needed should also be 150 (no rollover to reduce scheduled_due)
        assert_eq!(insurance.needed(), dec!(150), "needed should be 150");

        // Status should be Green because budget (150) >= savings_need (150)
        assert_eq!(
            insurance.obligation_status(),
            super::ObligationStatus::Green,
            "Status should be Green when budget matches need"
        );
    }

    #[test]
    fn test_integration_rollover_covers_scheduled_due_but_not_savings() {
        use crate::models::Recurrence;

        let transactions: Vec<Transaction> = vec![];
        let archived: Vec<String> = vec![];
        let category_order = vec!["Bills".to_string()];
        let hidden_categories: Vec<String> = vec![];
        let ignored_categories: Vec<String> = vec![];
        let inflow_categories: Vec<String> = vec![];
        let folded_headers: Vec<String> = vec![];
        let targets: Vec<CategoryTarget> = vec![];

        // Two schedules: one due this month, one due later
        let schedules = vec![
            make_schedule(
                "Bills",
                dec!(-100),
                Recurrence::Monthly(15),
                "2026-03-15", // Due this month
                "2026-01-01",
            ),
            make_schedule(
                "Bills",
                dec!(-600),
                Recurrence::Quarterly,
                "2026-06-01", // Due in 3 months
                "2026-01-01",
            ),
        ];

        // Budget 100 in Feb (creates rollover of 100 for March)
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut feb_budgets: HashMap<String, Decimal> = HashMap::new();
        feb_budgets.insert("Bills".to_string(), dec!(100));
        all_budgets.insert("2026-02".to_string(), feb_budgets);

        // In March, don't budget anything yet
        let (items, _, _, _) = build_budget_items(
            &transactions,
            "2026-03",
            &archived,
            &category_order,
            &all_budgets,
            &hidden_categories,
            &ignored_categories,
            &folded_headers,
            &schedules,
            &targets,
            &inflow_categories,
            None,
            "2026-03",
        );

        let bills = items
            .iter()
            .find_map(|item| match item {
                super::BudgetItem::Category(cs) if cs.category == "Bills" => Some(cs),
                _ => None,
            })
            .expect("Bills category should exist");

        // Rollover = 100 (from Feb)
        // But scheduled_due in March consumed 100 from rollover calculation
        // (see rollover.rs: balance = net + budget - scheduled_due)
        // So actual rollover entering March = 100 - 100 = 0? No wait...
        // Actually the rollover calculation happens BEFORE March, so:
        // Feb: budget 100, no scheduled_due -> rollover to Mar = 100
        // Mar: scheduled_due = 100, but that's subtracted in the NEXT rollover calc

        // Let me trace through: the rollover for "viewing March" is calculated
        // by processing months BEFORE March. So Feb budget creates rollover.
        // scheduled_due for March is NOT yet subtracted from rollover when viewing March.

        assert_eq!(bills.rollover, dec!(100), "Rollover should be 100");
        assert_eq!(
            bills.scheduled_due,
            dec!(100),
            "scheduled_due should be 100"
        );

        // scheduled_savings_needed for quarterly 600 due in June (3 months away)
        // remaining = 600 - accumulated_savings, accumulated = rollover + net = 100
        // remaining = 500, months = 3, savings = 500/3 ≈ 166.67
        assert!(
            bills.scheduled_savings_needed > dec!(160),
            "scheduled_savings_needed should be ~167"
        );

        // needed = uncovered_due + scheduled_savings_needed
        // uncovered_due = max(0, 100 - 100) = 0 (rollover covers scheduled_due)
        // needed = 0 + 166.67 = 166.67
        assert!(
            bills.needed() > dec!(160),
            "needed ({}) should be ~167 (rollover covers due, but savings still needed)",
            bills.needed()
        );

        // Status: balance = 100, scheduled_due = 100
        // balance >= scheduled_due -> not Red
        // savings_contribution = 0 (no budget this month)
        // savings_need = 166.67
        // 0 < 166.67 -> Yellow
        assert_eq!(
            bills.obligation_status(),
            super::ObligationStatus::Yellow,
            "Status should be Yellow (can cover due, but haven't budgeted for savings)"
        );
    }

    #[test]
    fn test_integration_no_double_counting_in_multi_month_scenario() {
        // This is the exact scenario from the bug report:
        // - Yearly scheduled payment
        // - User budgets correctly in month 1
        // - In month 2, needed should show the SAME amount (steady state), not 0
        use crate::models::Recurrence;

        let transactions: Vec<Transaction> = vec![];
        let archived: Vec<String> = vec![];
        let category_order = vec!["Insurance".to_string()];
        let hidden_categories: Vec<String> = vec![];
        let ignored_categories: Vec<String> = vec![];
        let inflow_categories: Vec<String> = vec![];
        let folded_headers: Vec<String> = vec![];
        let targets: Vec<CategoryTarget> = vec![];

        // Yearly payment of 1200 due in December
        let schedules = vec![make_schedule(
            "Insurance",
            dec!(-1200),
            Recurrence::Yearly,
            "2026-12-01",
            "2026-01-01",
        )];

        // In Feb (10 months until Dec), steady-state savings = 1200/10 = 120
        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut feb_budgets: HashMap<String, Decimal> = HashMap::new();
        feb_budgets.insert("Insurance".to_string(), dec!(120));
        all_budgets.insert("2026-02".to_string(), feb_budgets);

        // Check Feb (month 1)
        let (items_feb, _, _, _) = build_budget_items(
            &transactions,
            "2026-02",
            &archived,
            &category_order,
            &all_budgets,
            &hidden_categories,
            &ignored_categories,
            &folded_headers,
            &schedules,
            &targets,
            &inflow_categories,
            None,
            "2026-02",
        );

        let insurance_feb = items_feb
            .iter()
            .find_map(|item| match item {
                super::BudgetItem::Category(cs) if cs.category == "Insurance" => Some(cs),
                _ => None,
            })
            .expect("Insurance category should exist");

        // Feb: no rollover, scheduled_savings = 1200/10 = 120, needed = 120
        assert_eq!(insurance_feb.rollover, dec!(0));
        assert_eq!(insurance_feb.scheduled_savings_needed, dec!(120));
        assert_eq!(insurance_feb.needed(), dec!(120));
        assert_eq!(
            insurance_feb.obligation_status(),
            super::ObligationStatus::Green
        );

        // Now check March (month 2) - user budgets 120 again
        let mut mar_budgets: HashMap<String, Decimal> = HashMap::new();
        mar_budgets.insert("Insurance".to_string(), dec!(120));
        all_budgets.insert("2026-03".to_string(), mar_budgets);

        let (items_mar, _, _, _) = build_budget_items(
            &transactions,
            "2026-03",
            &archived,
            &category_order,
            &all_budgets,
            &hidden_categories,
            &ignored_categories,
            &folded_headers,
            &schedules,
            &targets,
            &inflow_categories,
            None,
            "2026-03",
        );

        let insurance_mar = items_mar
            .iter()
            .find_map(|item| match item {
                super::BudgetItem::Category(cs) if cs.category == "Insurance" => Some(cs),
                _ => None,
            })
            .expect("Insurance category should exist");

        // March: rollover = 120 (from Feb)
        assert_eq!(insurance_mar.rollover, dec!(120));

        // accumulated_savings = 120, remaining = 1080, months = 9
        // scheduled_savings_needed = 1080/9 = 120 (same as Feb!)
        assert_eq!(insurance_mar.scheduled_savings_needed, dec!(120));

        // KEY TEST: needed should be 120, NOT 0
        // The old buggy code would give: needed = 120 - 120 (rollover) = 0
        assert_eq!(
            insurance_mar.needed(),
            dec!(120),
            "BUG REGRESSION: needed should be 120, not reduced by rollover"
        );

        // With budget = 120 and needed = 120, status should be Green
        assert_eq!(
            insurance_mar.obligation_status(),
            super::ObligationStatus::Green
        );

        // Now test what happens if user DOESN'T budget in March
        all_budgets.remove("2026-03");

        let (items_mar_no_budget, _, _, _) = build_budget_items(
            &transactions,
            "2026-03",
            &archived,
            &category_order,
            &all_budgets,
            &hidden_categories,
            &ignored_categories,
            &folded_headers,
            &schedules,
            &targets,
            &inflow_categories,
            None,
            "2026-03",
        );

        let insurance_mar_no_budget = items_mar_no_budget
            .iter()
            .find_map(|item| match item {
                super::BudgetItem::Category(cs) if cs.category == "Insurance" => Some(cs),
                _ => None,
            })
            .expect("Insurance category should exist");

        // needed should STILL be 120 (the savings requirement doesn't go away)
        assert_eq!(
            insurance_mar_no_budget.needed(),
            dec!(120),
            "needed should still be 120 even without budget"
        );

        // Status should be Yellow (haven't budgeted this month's contribution)
        assert_eq!(
            insurance_mar_no_budget.obligation_status(),
            super::ObligationStatus::Yellow,
            "BUG REGRESSION: status should be Yellow when no budget, not Green"
        );
    }

    #[test]
    fn test_integration_activity_affects_savings_calculation() {
        // Test that spending/income in a category correctly affects scheduled_savings_needed
        use crate::models::Recurrence;

        let category_order = vec!["Insurance".to_string()];
        let archived: Vec<String> = vec![];
        let hidden_categories: Vec<String> = vec![];
        let ignored_categories: Vec<String> = vec![];
        let inflow_categories: Vec<String> = vec![];
        let folded_headers: Vec<String> = vec![];
        let targets: Vec<CategoryTarget> = vec![];

        let schedules = vec![make_schedule(
            "Insurance",
            dec!(-1200),
            Recurrence::Yearly,
            "2026-12-01",
            "2026-01-01",
        )];

        // Transaction: received 50 refund in the Insurance category
        let transactions = vec![make_transaction(
            "Checking",
            "2026-02-15",
            "Insurance",
            dec!(50), // Positive = inflow
        )];

        let all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();

        let (items, _, _, _) = build_budget_items(
            &transactions,
            "2026-02",
            &archived,
            &category_order,
            &all_budgets,
            &hidden_categories,
            &ignored_categories,
            &folded_headers,
            &schedules,
            &targets,
            &inflow_categories,
            None,
            "2026-02",
        );

        let insurance = items
            .iter()
            .find_map(|item| match item {
                super::BudgetItem::Category(cs) if cs.category == "Insurance" => Some(cs),
                _ => None,
            })
            .expect("Insurance category should exist");

        // accumulated_savings = rollover (0) + net (50) = 50
        // remaining = 1200 - 50 = 1150, months = 10
        // scheduled_savings_needed = 1150/10 = 115
        assert_eq!(insurance.inflow, dec!(50));
        assert_eq!(insurance.net(), dec!(50));
        assert_eq!(insurance.scheduled_savings_needed, dec!(115));

        // Status check uses: budget + net >= savings_need
        // So needed = savings_need - net = 115 - 50 = 65
        // With budget=65: contribution = 65 + 50 = 115 >= 115 (green)
        assert_eq!(insurance.needed(), dec!(65));

        // Status: savings_contribution = budget (0) + net (50) = 50
        // savings_need = 115
        // 50 < 115 -> Yellow (no budget yet, but user only needs to budget 65 to go green)
        assert_eq!(
            insurance.obligation_status(),
            super::ObligationStatus::Yellow,
            "Income helps but doesn't fully cover savings need"
        );
    }

    #[test]
    fn test_status_indicator_span_green() {
        let span = status_indicator_span(ObligationStatus::Green);
        assert_eq!(span.style.fg, Some(Color::Green));
        assert!(span.content.contains('●'));
    }

    #[test]
    fn test_status_indicator_span_yellow() {
        let span = status_indicator_span(ObligationStatus::Yellow);
        assert_eq!(span.style.fg, Some(Color::Yellow));
        assert!(span.content.contains('●'));
    }

    #[test]
    fn test_status_indicator_span_red() {
        let span = status_indicator_span(ObligationStatus::Red);
        assert_eq!(span.style.fg, Some(Color::Red));
        assert!(span.content.contains('●'));
    }

    #[test]
    fn test_status_indicator_span_hidden() {
        let span = status_indicator_span(ObligationStatus::Hidden);
        assert_eq!(span.style.fg, None);
        assert!(!span.content.contains('●'));
    }

    #[test]
    fn test_status_indicator_uses_obligation_status() {
        // This test verifies that the rendering uses obligation_status() correctly.
        // The bug was that render_category_row had inline logic that differed from
        // obligation_status(). By extracting status_indicator_span() and using
        // obligation_status() to call it, we ensure consistency.
        //
        // Test the critical case: rollover covers obligations, but no budget set.
        // The OLD buggy code would show green (balance >= obligations).
        // The CORRECT behavior is yellow (this month's contribution < savings need).
        let cs = CategorySum {
            category: "Test".to_string(),
            rollover: dec!(200), // More than enough to cover obligations
            inflow: Decimal::ZERO,
            outflow: Decimal::ZERO,
            budget: None, // NO budget set for this month
            avg_12m_spending: None,
            scheduled_due: Decimal::ZERO,
            scheduled_savings_needed: dec!(100),
            scheduled_savings_accumulated: Decimal::ZERO,
            target_needed: Decimal::ZERO,
            all_cleared: false,
        };

        // Verify obligation_status returns Yellow
        assert_eq!(cs.obligation_status(), ObligationStatus::Yellow);

        // Verify status_indicator_span produces yellow for Yellow status
        let span = status_indicator_span(cs.obligation_status());
        assert_eq!(
            span.style.fg,
            Some(Color::Yellow),
            "Status should be yellow when balance covers obligations but no budget set"
        );
    }

    #[test]
    fn test_status_indicator_all_statuses() {
        // Exhaustively test that each status maps to the expected color
        let test_cases = [
            (ObligationStatus::Green, Some(Color::Green)),
            (ObligationStatus::Yellow, Some(Color::Yellow)),
            (ObligationStatus::Red, Some(Color::Red)),
            (ObligationStatus::Hidden, None),
        ];

        for (status, expected_color) in test_cases {
            let span = status_indicator_span(status);
            assert_eq!(
                span.style.fg, expected_color,
                "status_indicator_span({:?}) should have fg color {:?}",
                status, expected_color
            );
        }
    }

    // Tests for activity_style
    #[test]
    fn test_activity_style_positive() {
        let style = activity_style(dec!(100));
        assert_eq!(style.fg, Some(Color::Green));
    }

    #[test]
    fn test_activity_style_negative() {
        let style = activity_style(dec!(-100));
        assert_eq!(style.fg, Some(Color::Red));
    }

    #[test]
    fn test_activity_style_zero() {
        let style = activity_style(dec!(0));
        assert_eq!(style.fg, None);
    }

    #[test]
    fn test_activity_style_small_positive() {
        let style = activity_style(dec!(0.01));
        assert_eq!(style.fg, Some(Color::Green));
    }

    #[test]
    fn test_activity_style_small_negative() {
        let style = activity_style(dec!(-0.01));
        assert_eq!(style.fg, Some(Color::Red));
    }

    // Tests for increment_month
    #[test]
    fn test_increment_month_middle_of_year() {
        assert_eq!(increment_month(2025, 6), (2025, 7));
    }

    #[test]
    fn test_increment_month_november_to_december() {
        // Month 11 should stay in same year
        assert_eq!(increment_month(2025, 11), (2025, 12));
    }

    #[test]
    fn test_increment_month_december_to_january() {
        // Month 12 should wrap to next year
        assert_eq!(increment_month(2025, 12), (2026, 1));
    }

    #[test]
    fn test_increment_month_january() {
        assert_eq!(increment_month(2025, 1), (2025, 2));
    }

    // Tests for is_future_month
    #[test]
    fn test_is_future_month_true() {
        assert!(is_future_month("2025-02", "2025-01"));
    }

    #[test]
    fn test_is_future_month_same() {
        assert!(!is_future_month("2025-01", "2025-01"));
    }

    #[test]
    fn test_is_future_month_past() {
        assert!(!is_future_month("2025-01", "2025-02"));
    }

    #[test]
    fn test_is_future_month_different_year() {
        assert!(is_future_month("2026-01", "2025-12"));
    }

    // Tests for months_between
    #[test]
    fn test_months_between_same_month() {
        assert_eq!(months_between("2025-03", "2025-03"), 0);
    }

    #[test]
    fn test_months_between_one_month() {
        assert_eq!(months_between("2025-03", "2025-04"), 1);
    }

    #[test]
    fn test_months_between_cross_year() {
        assert_eq!(months_between("2024-12", "2025-01"), 1);
    }

    #[test]
    fn test_months_between_negative() {
        assert_eq!(months_between("2025-06", "2025-03"), -3);
    }

    #[test]
    fn test_months_between_full_year() {
        assert_eq!(months_between("2024-03", "2025-03"), 12);
    }

    #[test]
    fn test_months_between_invalid_from() {
        assert_eq!(months_between("invalid", "2025-03"), 0);
    }

    #[test]
    fn test_months_between_invalid_to() {
        assert_eq!(months_between("2025-03", "invalid"), 0);
    }

    // Tests for previous_month
    #[test]
    fn test_previous_month_basic() {
        assert_eq!(previous_month("2025-06"), Some("2025-05".to_string()));
    }

    #[test]
    fn test_previous_month_year_boundary() {
        assert_eq!(previous_month("2025-01"), Some("2024-12".to_string()));
    }

    #[test]
    fn test_previous_month_invalid_format() {
        assert_eq!(previous_month("invalid"), None);
    }

    // Tests for generate_future_months
    #[test]
    fn test_generate_future_months_basic() {
        let months = generate_future_months("2025-06", 3);
        assert_eq!(months, vec!["2025-07", "2025-08", "2025-09"]);
    }

    #[test]
    fn test_generate_future_months_cross_year() {
        let months = generate_future_months("2025-11", 3);
        assert_eq!(months, vec!["2025-12", "2026-01", "2026-02"]);
    }

    #[test]
    fn test_generate_future_months_invalid() {
        let months = generate_future_months("invalid", 3);
        assert!(months.is_empty());
    }

    #[test]
    fn test_generate_future_months_zero() {
        let months = generate_future_months("2025-06", 0);
        assert!(months.is_empty());
    }

    // Tests for parse_month
    #[test]
    fn test_parse_month_valid() {
        assert_eq!(parse_month("2025-06"), Some((2025, 6)));
    }

    #[test]
    fn test_parse_month_single_digit_month() {
        assert_eq!(parse_month("2025-6"), Some((2025, 6)));
    }

    #[test]
    fn test_parse_month_invalid_format() {
        assert_eq!(parse_month("invalid"), None);
    }

    #[test]
    fn test_parse_month_empty() {
        assert_eq!(parse_month(""), None);
    }

    // Tests for calculate_scheduled_due
    #[test]
    fn test_scheduled_due_positive_amount_excluded() {
        // Positive amounts (inflows) should be excluded
        let schedules = vec![make_schedule(
            "Income",
            dec!(1000), // Positive amount
            Recurrence::Monthly(15),
            "2025-03-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_due(&schedules, "Income", "2025-03");
        assert_eq!(result, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_due_zero_amount_excluded() {
        // Zero amount should be excluded
        let schedules = vec![make_schedule(
            "Test",
            dec!(0),
            Recurrence::Monthly(15),
            "2025-03-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_due(&schedules, "Test", "2025-03");
        assert_eq!(result, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_due_different_category() {
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-100),
            Recurrence::Monthly(15),
            "2025-03-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_due(&schedules, "Other", "2025-03");
        assert_eq!(result, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_due_different_month() {
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-100),
            Recurrence::Monthly(15),
            "2025-04-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_due(&schedules, "Bills", "2025-03");
        assert_eq!(result, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_due_returns_absolute_value() {
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-150),
            Recurrence::Monthly(15),
            "2025-03-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_due(&schedules, "Bills", "2025-03");
        assert_eq!(result, dec!(150));
    }

    // Tests for calculate_scheduled_savings_needed edge cases
    #[test]
    fn test_scheduled_savings_historical_month() {
        // Historical months should return zero
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-300),
            Recurrence::Quarterly,
            "2025-06-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-02", // viewing a past month
            Decimal::ZERO,
            "2025-03", // current month is later
        );
        assert_eq!(result.needed, Decimal::ZERO);
        assert_eq!(result.accumulated, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_savings_positive_amount_excluded() {
        let schedules = vec![make_schedule(
            "Income",
            dec!(1000), // Positive amount (inflow)
            Recurrence::Monthly(15),
            "2025-04-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Income",
            "2025-03",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, Decimal::ZERO);
    }

    #[test]
    fn test_scheduled_savings_monthly_recurrence_no_savings() {
        // Monthly or faster recurrence doesn't need savings between payments
        let schedules = vec![make_schedule(
            "Bills",
            dec!(-100),
            Recurrence::Monthly(15),
            "2025-04-15",
            "2024-01-01",
        )];
        let result = calculate_scheduled_savings_needed(
            &schedules,
            "Bills",
            "2025-03",
            Decimal::ZERO,
            "2025-03",
        );
        assert_eq!(result.needed, Decimal::ZERO);
    }

    // Tests for calculate_target_needed
    #[test]
    fn test_target_needed_no_target() {
        let targets: Vec<CategoryTarget> = vec![];
        let result = calculate_target_needed(&targets, "Test", "2025-03");
        assert_eq!(result, Decimal::ZERO);
    }

    #[test]
    fn test_target_needed_different_category() {
        let targets = vec![CategoryTarget {
            id: "1".to_string(),
            category_name: "Other".to_string(),
            target_amount: dec!(1200),
            target_date: "2026-01".to_string(),
            saved_amount: Decimal::ZERO,
            created_at: "2025-01-01".to_string(),
            recurrence: None,
        }];
        let result = calculate_target_needed(&targets, "Test", "2025-03");
        assert_eq!(result, Decimal::ZERO);
    }

    #[test]
    fn test_target_needed_already_met() {
        let targets = vec![CategoryTarget {
            id: "1".to_string(),
            category_name: "Test".to_string(),
            target_amount: dec!(1200),
            target_date: "2026-01".to_string(),
            saved_amount: dec!(1200), // Already saved the full amount
            created_at: "2025-01-01".to_string(),
            recurrence: None,
        }];
        let result = calculate_target_needed(&targets, "Test", "2025-03");
        assert_eq!(result, Decimal::ZERO);
    }

    #[test]
    fn test_target_needed_past_due() {
        // When the target date is in the past, should return remaining amount
        let targets = vec![CategoryTarget {
            id: "1".to_string(),
            category_name: "Test".to_string(),
            target_amount: dec!(1200),
            target_date: "2025-01".to_string(),
            saved_amount: dec!(800),
            created_at: "2024-01-01".to_string(),
            recurrence: None,
        }];
        let result = calculate_target_needed(&targets, "Test", "2025-03");
        assert_eq!(result, dec!(400)); // Remaining amount
    }

    #[test]
    fn test_target_needed_monthly_recurring() {
        let targets = vec![CategoryTarget {
            id: "1".to_string(),
            category_name: "Test".to_string(),
            target_amount: dec!(100),
            target_date: "".to_string(), // No end date
            saved_amount: Decimal::ZERO,
            created_at: "2025-01-01".to_string(),
            recurrence: Some(Recurrence::Monthly(15)),
        }];
        let result = calculate_target_needed(&targets, "Test", "2025-03");
        assert_eq!(result, dec!(100)); // Full amount each month
    }

    #[test]
    fn test_target_needed_quarterly_recurring() {
        let targets = vec![CategoryTarget {
            id: "1".to_string(),
            category_name: "Test".to_string(),
            target_amount: dec!(300),
            target_date: "".to_string(),
            saved_amount: Decimal::ZERO,
            created_at: "2025-01-01".to_string(),
            recurrence: Some(Recurrence::Quarterly),
        }];
        let result = calculate_target_needed(&targets, "Test", "2025-03");
        assert_eq!(result, dec!(100)); // 300 / 3 months
    }

    #[test]
    fn test_target_needed_recurring_past_end_date() {
        let targets = vec![CategoryTarget {
            id: "1".to_string(),
            category_name: "Test".to_string(),
            target_amount: dec!(100),
            target_date: "2025-01".to_string(), // End date in the past
            saved_amount: Decimal::ZERO,
            created_at: "2024-01-01".to_string(),
            recurrence: Some(Recurrence::Monthly(15)),
        }];
        let result = calculate_target_needed(&targets, "Test", "2025-03");
        assert_eq!(result, Decimal::ZERO); // Past end date
    }

    // Test extract_month
    #[test]
    fn test_extract_month_basic() {
        assert_eq!(extract_month("2025-03-15"), "2025-03");
    }

    #[test]
    fn test_extract_month_with_time() {
        assert_eq!(extract_month("2025-03-15T10:30:00"), "2025-03");
    }

    #[test]
    fn test_extract_month_short_string() {
        assert_eq!(extract_month("2025"), "");
    }

    #[test]
    fn test_extract_month_empty() {
        assert_eq!(extract_month(""), "");
    }
}
