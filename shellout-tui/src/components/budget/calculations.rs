use std::collections::{HashMap, HashSet};

use ratatui::{
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Cell, Row},
};
use rust_decimal::Decimal;

use crate::models::{CategoryTarget, ScheduledTransaction, Transaction};

use super::{
    BudgetItem, CategorySum, ObligationStatus, aggregate_category_sums, header_name,
    is_header_entry,
};

// Re-export from shellout-core (used by other modules and tests)
#[allow(unused_imports)]
pub use shellout_core::calculations::{
    CategorySumsContext, CategoryTotals, ScheduledSavingsResult, calculate_monthly_totals,
    calculate_scheduled_due, calculate_scheduled_savings_needed, calculate_target_needed,
    create_category_sums,
};
#[allow(unused_imports)]
pub use shellout_core::month_utils::{
    build_months_list, current_month, decrement_month, extract_month, generate_future_months,
    increment_month, is_future_month, months_between, parse_month, previous_month,
};
#[allow(unused_imports)]
pub use shellout_core::stats::calculate_category_stats;

pub const MONTH_TAB_WIDTH: usize = 10;
pub const AMOUNT_COLUMN_WIDTH: u16 = 12;
pub const DEFAULT_VISIBLE_MONTHS: usize = 8;
pub const EMPTY_AMOUNT: &str = "      0.00";
const DASH_CELL: &str = "         -";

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
    let rollover_result = shellout_core::rollover::calculate_rollover_for_month(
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

/// Builds a right-aligned amount cell with the given style.
fn amount_cell(value: Decimal, style: Style) -> Cell<'static> {
    Cell::from(format_amount(value)).style(style)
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
        amount_cell(activity, grey_style)
    } else {
        amount_cell(activity, activity_style_val)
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
        amount_cell(available, grey_style)
    } else {
        amount_cell(available, activity_style(available))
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

        let status_indicator = status_indicator_span(worst_status);

        if is_special_header {
            let agg_style = Style::new().bold().fg(Color::DarkGray);
            Row::new(vec![
                Cell::from(format!("{} {} ", indicator, name)).style(header_style),
                Cell::from(budget_text).style(agg_style),
                Cell::from(avg_text).style(agg_style),
                amount_cell(activity, agg_style),
                Cell::from(Line::from(vec![
                    Span::styled(format_amount(obligations), agg_style),
                    Span::styled(" ●", agg_style),
                ])),
                amount_cell(available, agg_style),
                Cell::from(""),
            ])
        } else {
            Row::new(vec![
                Cell::from(format!("{} {} ", indicator, name)).style(header_style),
                Cell::from(budget_text),
                Cell::from(avg_text),
                amount_cell(activity, activity_style(activity)),
                Cell::from(Line::from(vec![
                    Span::raw(format_amount(obligations)),
                    status_indicator,
                ])),
                amount_cell(available, activity_style(available)),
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
mod tests;
