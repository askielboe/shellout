use std::collections::{HashMap, HashSet};

use chrono::Datelike;
use ratatui::{
    style::{Color, Style, Stylize},
    widgets::{Cell, Row},
};
use rust_decimal::Decimal;

use crate::models::{CategoryTarget, ScheduledTransaction, Transaction};
use crate::utils::truncate;

use super::rollover::RolloverResult;
use super::{
    BudgetItem, CategorySum, MonthStats, aggregate_category_sums, header_name, is_header_entry,
};

pub const MONTH_TAB_WIDTH: usize = 10;
pub const AMOUNT_COLUMN_WIDTH: u16 = 12;
pub const DEFAULT_VISIBLE_MONTHS: usize = 8;
pub const EMPTY_AMOUNT: &str = "      0.00";
const DASH_CELL: &str = "         -";

pub fn format_amount(value: Decimal) -> String {
    format!("{:>10.2}", value)
}

pub fn format_amount_or_dash(value: Decimal) -> String {
    if value == Decimal::ZERO {
        EMPTY_AMOUNT.to_string()
    } else {
        format_amount(value)
    }
}

pub fn amount_style(value: Decimal) -> Style {
    if value == Decimal::ZERO {
        Style::new().fg(Color::DarkGray)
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

pub fn calculate_month_stats(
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

pub fn calculate_complete_stats(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    budgets: &HashMap<String, Decimal>,
    ignored_categories: &[String],
    rollover_disabled_categories: &[String],
    items: &[BudgetItem],
    total_overspent: Decimal,
    total_rollover: Decimal,
    budget_start_date: Option<&str>,
) -> MonthStats {
    let mut stats = calculate_month_stats(
        transactions,
        month,
        archived,
        budgets,
        ignored_categories,
        budget_start_date,
    );
    stats.total_overspent = total_overspent;
    stats.total_rollover = total_rollover;

    let rollover_disabled_balance: Decimal = items
        .iter()
        .filter_map(|item| match item {
            BudgetItem::Category(cs)
                if rollover_disabled_categories.contains(&cs.category)
                    && !ignored_categories.contains(&cs.category) =>
            {
                Some(cs.balance())
            }
            _ => None,
        })
        .sum();
    stats.total_inflow += rollover_disabled_balance;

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
        let totals = category_map
            .entry(category)
            .or_insert_with(CategoryTotals::new);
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
                        if matches!(
                            get_category_placement(
                                future_entry,
                                hidden_categories,
                                ignored_categories
                            ),
                            CategoryPlacement::Normal
                        ) {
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
    rollover_cache: &HashMap<String, RolloverResult>,
    budget_start_date: Option<&str>,
) -> (Vec<BudgetItem>, Decimal) {
    let mut category_map =
        calculate_monthly_totals(transactions, month, archived, budget_start_date);
    for entry in category_order {
        if !is_header_entry(entry) && !category_map.contains_key(entry) {
            category_map.insert(entry.clone(), CategoryTotals::new());
        }
    }
    let budgets = all_budgets.get(month).cloned().unwrap_or_default();
    let rollover_result = rollover_cache.get(month).cloned().unwrap_or_default();
    let mut sums = create_category_sums(
        category_map,
        month,
        &budgets,
        &rollover_result.rollovers,
        schedules,
        targets,
    );
    sort_category_sums(&mut sums, category_order);
    let items = build_items_from_sums(
        sums,
        category_order,
        hidden_categories,
        ignored_categories,
        folded_headers,
    );
    (items, rollover_result.total_overspent)
}

pub fn render_category_row(
    cs: &CategorySum,
    is_ignored: bool,
    rollover_disabled: bool,
) -> Row<'static> {
    let grey_style = Style::new().fg(Color::DarkGray);

    let net = cs.net();
    let net_style = if is_ignored {
        grey_style
    } else {
        amount_style(net)
    };

    let balance = cs.balance();
    let needed = cs.needed();

    let balance_cell = if rollover_disabled {
        Cell::from(DASH_CELL)
    } else if is_ignored {
        Cell::from(format!("{:>10.2}", balance)).style(grey_style)
    } else {
        Cell::from(format!("{:>10.2}", balance)).style(amount_style(balance))
    };

    let needed_cell = if rollover_disabled {
        Cell::from(DASH_CELL)
    } else if is_ignored {
        Cell::from(format!("{:>10.2}", needed)).style(grey_style)
    } else {
        Cell::from(format!("{:>10.2}", needed))
    };

    let budget_cell = if rollover_disabled {
        Cell::from(DASH_CELL)
    } else {
        let budget_text = cs
            .budget
            .map(|a| format!("{:>10.2}", a))
            .unwrap_or_else(|| EMPTY_AMOUNT.to_string());
        let budget_style = if is_ignored { grey_style } else { Style::new() };
        Cell::from(budget_text).style(budget_style)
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

    let inflow_style = if is_ignored || cs.inflow == Decimal::ZERO {
        grey_style
    } else {
        Style::new().fg(Color::Green)
    };
    let outflow_style = if is_ignored || cs.outflow == Decimal::ZERO {
        grey_style
    } else {
        Style::new().fg(Color::Red)
    };

    let rollover_cell = if rollover_disabled {
        Cell::from(DASH_CELL)
    } else if is_ignored {
        Cell::from(format!("{:>10.2}", cs.rollover)).style(grey_style)
    } else if cs.rollover == Decimal::ZERO {
        Cell::from(EMPTY_AMOUNT)
    } else {
        Cell::from(format!("{:>10.2}", cs.rollover)).style(amount_style(cs.rollover))
    };

    let status_cell = if rollover_disabled {
        Cell::from("●").style(amount_style(net))
    } else if is_ignored {
        Cell::from("●").style(grey_style)
    } else {
        Cell::from("●").style(cs.balance_urgency().style())
    };

    Row::new(vec![
        Cell::from(format!(
            "{}{} {}",
            cleared_indicator,
            rollover_indicator,
            truncate(category_name, 27)
        ))
        .style(category_style),
        rollover_cell,
        Cell::from(format!("{:>10.2}", cs.inflow)).style(inflow_style),
        Cell::from(format!("{:>10.2}", cs.outflow)).style(outflow_style),
        Cell::from(format!("{:>10.2}", net)).style(net_style),
        needed_cell,
        budget_cell,
        balance_cell,
        status_cell,
    ])
}

pub fn render_header_row(name: &str, aggregate: &Option<CategorySum>) -> Row<'static> {
    let indicator = if aggregate.is_some() { "▶" } else { "▼" };
    let header_style = Style::new().bold().fg(Color::Yellow);
    let grey_style = Style::new().fg(Color::DarkGray);
    let is_special_header = name == "Ignored" || name == "Hidden";

    if let Some(agg) = aggregate {
        let budget_text = agg.budget.map_or(EMPTY_AMOUNT.to_string(), format_amount);

        if is_special_header {
            let agg_style = Style::new().bold().fg(Color::DarkGray);
            Row::new(vec![
                Cell::from(format!("{} {} ", indicator, name)).style(header_style),
                Cell::from(format_amount_or_dash(agg.rollover)).style(agg_style),
                Cell::from(format_amount(agg.inflow)).style(agg_style),
                Cell::from(format_amount(agg.outflow)).style(agg_style),
                Cell::from(format_amount(agg.net())).style(agg_style),
                Cell::from(format_amount_or_dash(agg.needed())).style(agg_style),
                Cell::from(budget_text).style(agg_style),
                Cell::from(format_amount_or_dash(agg.balance())).style(agg_style),
                Cell::from(""),
            ])
        } else {
            let inflow_style = if agg.inflow == Decimal::ZERO {
                grey_style
            } else {
                Style::new().fg(Color::Green)
            };
            let outflow_style = if agg.outflow == Decimal::ZERO {
                grey_style
            } else {
                Style::new().fg(Color::Red)
            };
            let rollover_style = if agg.rollover == Decimal::ZERO {
                grey_style
            } else {
                amount_style(agg.rollover)
            };

            Row::new(vec![
                Cell::from(format!("{} {} ", indicator, name)).style(header_style),
                Cell::from(format_amount_or_dash(agg.rollover)).style(rollover_style),
                Cell::from(format_amount(agg.inflow)).style(inflow_style),
                Cell::from(format_amount(agg.outflow)).style(outflow_style),
                Cell::from(format_amount(agg.net())).style(amount_style(agg.net())),
                Cell::from(format_amount_or_dash(agg.needed())),
                Cell::from(budget_text),
                Cell::from(format_amount_or_dash(agg.balance())).style(amount_style(agg.balance())),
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
            Cell::from(""),
            Cell::from(""),
        ])
    }
}

#[cfg(test)]
pub fn calculate_category_sums(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    category_order: &[String],
) -> Vec<CategorySum> {
    use super::rollover::build_rollover_cache;
    let rollover_cache = build_rollover_cache(transactions, archived, &HashMap::new(), None, &[]);
    let (items, _) = build_budget_items(
        transactions,
        month,
        archived,
        category_order,
        &HashMap::new(),
        &[],
        &[],
        &[],
        &[],
        &[],
        &rollover_cache,
        None,
    );
    items
        .into_iter()
        .filter_map(|item| match item {
            BudgetItem::Category(sum) => Some(sum),
            BudgetItem::Header(_, _) => None,
        })
        .collect()
}
