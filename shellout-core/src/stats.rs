use std::collections::HashMap;

use rust_decimal::Decimal;

use crate::models::{CategoryStats, MonthlyDataPoint, Transaction};

/// Calculates the average of a slice of Decimal values.
pub fn calculate_average(values: &[Decimal]) -> Decimal {
    if values.is_empty() {
        Decimal::ZERO
    } else {
        values.iter().sum::<Decimal>() / Decimal::from(values.len())
    }
}

/// Calculates the average of the last `n` values.
pub fn last_n_average(values: &[Decimal], n: usize) -> Decimal {
    let last_n: Vec<Decimal> = values.iter().rev().take(n).copied().collect();
    calculate_average(&last_n)
}

/// Calculates spending statistics for a single category.
pub fn calculate_category_stats(
    transactions: &[Transaction],
    category: &str,
    archived: &[String],
    budget_start_date: Option<&str>,
) -> CategoryStats {
    calculate_stats_impl(transactions, archived, budget_start_date, |t| {
        t.display_category() == category
    })
}

/// Calculates aggregated statistics for multiple categories (used for header summaries).
pub fn calculate_header_stats(
    transactions: &[Transaction],
    categories: &[String],
    archived: &[String],
    budget_start_date: Option<&str>,
) -> CategoryStats {
    calculate_stats_impl(transactions, archived, budget_start_date, |t| {
        categories.contains(&t.display_category().to_string())
    })
}

fn calculate_stats_impl<F>(
    transactions: &[Transaction],
    archived: &[String],
    budget_start_date: Option<&str>,
    category_filter: F,
) -> CategoryStats
where
    F: Fn(&Transaction) -> bool,
{
    let mut monthly_data: HashMap<String, (Decimal, Decimal)> = HashMap::new();

    for t in transactions {
        if archived.contains(&t.account_name)
            || !t.is_on_or_after(budget_start_date)
            || !category_filter(t)
        {
            continue;
        }
        let month = t.date.get(0..7).unwrap_or("").to_string();
        let (income, spending) = monthly_data
            .entry(month)
            .or_insert((Decimal::ZERO, Decimal::ZERO));
        if t.amount >= Decimal::ZERO {
            *income += t.amount;
        } else {
            *spending += t.amount.abs();
        }
    }

    let mut months: Vec<_> = monthly_data.keys().cloned().collect();
    months.sort();

    let monthly_spending: Vec<MonthlyDataPoint> = months
        .iter()
        .map(|m| {
            let (income, spending) = monthly_data
                .get(m)
                .copied()
                .unwrap_or((Decimal::ZERO, Decimal::ZERO));
            MonthlyDataPoint {
                month: m.clone(),
                income,
                spending,
            }
        })
        .collect();

    // Use net activity (inflow - outflow) per month for averages
    let all_net: Vec<Decimal> = monthly_spending
        .iter()
        .map(|dp| (dp.income - dp.spending).abs())
        .collect();

    CategoryStats {
        avg_all_time: calculate_average(&all_net),
        avg_12_months: last_n_average(&all_net, 12),
        avg_6_months: last_n_average(&all_net, 6),
        avg_3_months: last_n_average(&all_net, 3),
        monthly_data: monthly_spending,
    }
}
