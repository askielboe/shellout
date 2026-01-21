use std::collections::{HashMap, HashSet};

use rust_decimal::Decimal;

use crate::models::Transaction;

use super::calculations::{CategoryTotals, calculate_monthly_totals, extract_month};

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
pub fn calculate_rollovers(
    transactions: &[Transaction],
    target_month: &str,
    archived: &[String],
    all_budgets: &HashMap<String, HashMap<String, Decimal>>,
    budget_start_date: Option<&str>,
    rollover_disabled_categories: &[String],
) -> RolloverResult {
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

        let month_totals =
            calculate_monthly_totals(transactions, month, archived, budget_start_date);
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

pub fn build_rollover_cache(
    transactions: &[Transaction],
    archived: &[String],
    all_budgets: &HashMap<String, HashMap<String, Decimal>>,
    budget_start_date: Option<&str>,
    rollover_disabled_categories: &[String],
) -> HashMap<String, RolloverResult> {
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
        monthly_totals.insert(
            month.clone(),
            calculate_monthly_totals(transactions, month, archived, budget_start_date),
        );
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
