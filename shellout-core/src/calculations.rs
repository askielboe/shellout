use std::collections::{HashMap, HashSet};

use rust_decimal::Decimal;

use crate::models::{CategorySum, CategoryTarget, Recurrence, ScheduledTransaction, Transaction};
use crate::month_utils::months_between;
use crate::stats::calculate_category_stats;

/// Result of scheduled savings calculation.
#[derive(Debug, PartialEq, uniffi::Record)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScheduledSavingsResult {
    /// Amount needed to save this month
    pub needed: Decimal,
    /// Accumulated savings already reserved for future scheduled payments
    pub accumulated: Decimal,
}

/// Per-category inflow/outflow totals for a single month.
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

/// Context for building category sums.
pub struct CategorySumsContext<'a> {
    pub month: &'a str,
    pub budgets: &'a HashMap<String, Decimal>,
    pub transactions: &'a [Transaction],
    pub archived: &'a [String],
    pub budget_start_date: Option<&'a str>,
    pub rollovers: &'a HashMap<String, Decimal>,
    pub schedules: &'a [ScheduledTransaction],
    pub targets: &'a [CategoryTarget],
    pub today_month: &'a str,
}

/// Calculates the total scheduled payments due for a category in a specific month.
pub fn calculate_scheduled_due(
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

/// Calculates how much needs to be saved this month for future scheduled payments.
pub fn calculate_scheduled_savings_needed(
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

/// Calculates the monthly savings needed toward a category target.
pub fn calculate_target_needed(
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

/// Groups transactions by category for a specific month, producing totals.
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

/// Assembles per-category budget summaries from monthly totals and context.
pub fn create_category_sums(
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
