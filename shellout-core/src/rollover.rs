use std::collections::{HashMap, HashSet};

use rust_decimal::Decimal;

use crate::calculations::{CategoryTotals, calculate_monthly_totals};
use crate::models::{ScheduledTransaction, Transaction};
use crate::month_utils::extract_month;

/// Result of rollover calculation across months.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct RolloverResult {
    pub rollovers: HashMap<String, Decimal>,
    pub total_overspent: Decimal,
    /// Cumulative overbudget from previous months (budget > inflow)
    pub overbudget_rollover: Decimal,
}

/// Calculates per-category rollovers up to (but not including) the target month.
pub fn calculate_rollover_for_month(
    transactions: &[Transaction],
    archived: &[String],
    all_budgets: &HashMap<String, HashMap<String, Decimal>>,
    budget_start_date: Option<&str>,
    inflow_categories: &[String],
    schedules: &[ScheduledTransaction],
    target_month: &str,
) -> RolloverResult {
    let mut all_categories: HashSet<String> = transactions
        .iter()
        .filter(|t| !archived.contains(&t.account_name) && t.is_on_or_after(budget_start_date))
        .map(|t| t.display_category().to_string())
        .collect();
    all_categories.extend(
        all_budgets
            .values()
            .flat_map(|budgets| budgets.keys().cloned()),
    );
    all_categories.extend(schedules.iter().map(|schedule| schedule.category.clone()));

    let mut all_months: Vec<String> = transactions
        .iter()
        .filter(|t| !archived.contains(&t.account_name) && t.is_on_or_after(budget_start_date))
        .map(|t| extract_month(&t.date))
        .collect();

    all_months.extend(all_budgets.keys().cloned());
    all_months.extend(
        schedules
            .iter()
            .filter_map(|schedule| schedule.next_date.get(0..7).map(str::to_string)),
    );
    all_months.sort_unstable();
    all_months.dedup();
    all_months.retain(|month| month.as_str() < target_month);

    let mut rollovers: HashMap<String, Decimal> = all_categories
        .iter()
        .map(|category| (category.clone(), Decimal::ZERO))
        .collect();
    let mut total_overspent = Decimal::ZERO;
    let mut overbudget_rollover = Decimal::ZERO;

    for month in &all_months {
        let month_totals =
            calculate_monthly_totals(transactions, month, archived, budget_start_date);
        let scheduled_dues = calculate_scheduled_dues_for_month(schedules, month);

        // Calculate inflow for this month (positive amounts in inflow categories)
        let month_inflow: Decimal = month_totals
            .iter()
            .filter(|(cat, _)| inflow_categories.contains(cat))
            .map(|(_, totals)| totals.inflow)
            .sum();

        // Calculate total budget for this month (non-inflow categories only)
        let month_budget: Decimal = all_budgets
            .get(month)
            .map(|budgets| {
                budgets
                    .iter()
                    .filter(|(cat, _)| !inflow_categories.contains(cat))
                    .map(|(_, amount)| *amount)
                    .sum()
            })
            .unwrap_or(Decimal::ZERO);

        // Update cumulative overbudget: previous + (budget - inflow), but never negative
        overbudget_rollover =
            (overbudget_rollover + month_budget - month_inflow).max(Decimal::ZERO);

        process_month_rollovers(
            &all_categories,
            &mut rollovers,
            &mut total_overspent,
            &month_totals,
            all_budgets.get(month),
            &scheduled_dues,
        );

        apply_inflow_categories(&mut rollovers, inflow_categories);
    }

    RolloverResult {
        rollovers,
        total_overspent,
        overbudget_rollover,
    }
}

fn process_month_rollovers<S: std::hash::BuildHasher>(
    categories: &HashSet<String, S>,
    rollovers: &mut HashMap<String, Decimal>,
    total_overspent: &mut Decimal,
    month_totals: &HashMap<String, CategoryTotals>,
    month_budgets: Option<&HashMap<String, Decimal>>,
    scheduled_dues: &HashMap<String, Decimal>,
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
        let scheduled_due = scheduled_dues
            .get(category)
            .copied()
            .unwrap_or(Decimal::ZERO);
        let balance = net + budget - scheduled_due;
        let new_rollover = current_rollover + balance;
        if new_rollover < Decimal::ZERO {
            *total_overspent += new_rollover.abs();
            rollovers.insert(category.clone(), Decimal::ZERO);
        } else {
            rollovers.insert(category.clone(), new_rollover);
        }
    }
}

fn apply_inflow_categories(rollovers: &mut HashMap<String, Decimal>, inflow_categories: &[String]) {
    for category in inflow_categories {
        if let Some(rollover) = rollovers.get_mut(category) {
            *rollover = Decimal::ZERO;
        }
    }
}

fn calculate_scheduled_dues_for_month(
    schedules: &[ScheduledTransaction],
    month: &str,
) -> HashMap<String, Decimal> {
    let mut dues: HashMap<String, Decimal> = HashMap::new();
    for schedule in schedules {
        if schedule.amount >= Decimal::ZERO {
            continue;
        }
        let schedule_month = schedule.next_date.get(0..7).unwrap_or("");
        if schedule_month == month {
            *dues.entry(schedule.category.clone()).or_default() += schedule.amount.abs();
        }
    }
    dues
}

#[cfg(test)]
mod tests;
