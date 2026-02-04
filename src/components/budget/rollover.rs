use std::collections::{HashMap, HashSet};

use rust_decimal::Decimal;

use crate::models::{ScheduledTransaction, Transaction};

use super::calculations::{CategoryTotals, calculate_monthly_totals, extract_month};

#[derive(Clone, Default)]
pub struct RolloverResult {
    pub rollovers: HashMap<String, Decimal>,
    pub total_overspent: Decimal,
    pub total_rollover: Decimal,
    /// Cumulative overbudget from previous months (budget > inflow)
    pub overbudget_rollover: Decimal,
}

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

    for month_budgets in all_budgets.values() {
        for category in month_budgets.keys() {
            all_categories.insert(category.clone());
        }
    }
    for schedule in schedules {
        all_categories.insert(schedule.category.clone());
    }

    let mut all_months: Vec<String> = transactions
        .iter()
        .filter(|t| !archived.contains(&t.account_name) && t.is_on_or_after(budget_start_date))
        .map(|t| extract_month(&t.date))
        .collect();

    for budget_month in all_budgets.keys() {
        all_months.push(budget_month.clone());
    }
    for schedule in schedules {
        if let Some(month) = schedule.next_date.get(0..7) {
            all_months.push(month.to_string());
        }
    }
    all_months.sort();
    all_months.dedup();

    let months_to_process: Vec<String> = all_months
        .into_iter()
        .filter(|m| m.as_str() < target_month)
        .collect();

    let mut rollovers: HashMap<String, Decimal> = HashMap::new();
    let mut total_overspent = Decimal::ZERO;
    let mut total_rollover = Decimal::ZERO;
    let mut overbudget_rollover = Decimal::ZERO;

    for category in &all_categories {
        rollovers.insert(category.clone(), Decimal::ZERO);
    }

    for month in &months_to_process {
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

        total_rollover = apply_inflow_categories(&mut rollovers, inflow_categories);
    }

    RolloverResult {
        rollovers,
        total_overspent,
        total_rollover,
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

fn apply_inflow_categories(
    rollovers: &mut HashMap<String, Decimal>,
    inflow_categories: &[String],
) -> Decimal {
    let mut total_rollover = Decimal::ZERO;
    for category in inflow_categories {
        if let Some(rollover) = rollovers.get(category) {
            total_rollover += *rollover;
            rollovers.insert(category.clone(), Decimal::ZERO);
        }
    }
    total_rollover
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
mod tests {
    use super::*;

    #[test]
    fn test_budget_accumulates_across_months() {
        let transactions: Vec<Transaction> = vec![];
        let archived: Vec<String> = vec![];
        let inflow_categories: Vec<String> = vec![];
        let schedules: Vec<ScheduledTransaction> = vec![];

        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut feb_budgets: HashMap<String, Decimal> = HashMap::new();
        feb_budgets.insert("TestCat".to_string(), Decimal::from(100));
        all_budgets.insert("2026-02".to_string(), feb_budgets);

        let mut mar_budgets: HashMap<String, Decimal> = HashMap::new();
        mar_budgets.insert("TestCat".to_string(), Decimal::from(100));
        all_budgets.insert("2026-03".to_string(), mar_budgets);

        let feb_result = calculate_rollover_for_month(
            &transactions,
            &archived,
            &all_budgets,
            None,
            &inflow_categories,
            &schedules,
            "2026-02",
        );
        let mar_result = calculate_rollover_for_month(
            &transactions,
            &archived,
            &all_budgets,
            None,
            &inflow_categories,
            &schedules,
            "2026-03",
        );
        let apr_result = calculate_rollover_for_month(
            &transactions,
            &archived,
            &all_budgets,
            None,
            &inflow_categories,
            &schedules,
            "2026-04",
        );

        assert_eq!(
            feb_result.rollovers.get("TestCat").copied(),
            Some(Decimal::ZERO),
            "Feb rollover should be 0 at start"
        );
        assert_eq!(
            mar_result.rollovers.get("TestCat").copied(),
            Some(Decimal::from(100)),
            "Mar rollover should be 100 after budgeting 100 in Feb"
        );
        assert_eq!(
            apr_result.rollovers.get("TestCat").copied(),
            Some(Decimal::from(200)),
            "Apr rollover should be 200 after budgeting 100 in Feb + 100 in Mar"
        );
    }

    #[test]
    fn test_scheduled_due_consumes_budget() {
        use crate::models::Recurrence;

        let transactions: Vec<Transaction> = vec![];
        let archived: Vec<String> = vec![];
        let inflow_categories: Vec<String> = vec![];

        let schedule = ScheduledTransaction {
            id: "test".to_string(),
            description: "Test Payment".to_string(),
            category: "TestCat".to_string(),
            amount: Decimal::from(-100),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Monthly(1),
            next_date: "2026-03-01".to_string(),
            created_at: "2026-01-01".to_string(),
        };
        let schedules = vec![schedule];

        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut feb_budgets: HashMap<String, Decimal> = HashMap::new();
        feb_budgets.insert("TestCat".to_string(), Decimal::from(100));
        all_budgets.insert("2026-02".to_string(), feb_budgets);

        let mut mar_budgets: HashMap<String, Decimal> = HashMap::new();
        mar_budgets.insert("TestCat".to_string(), Decimal::from(100));
        all_budgets.insert("2026-03".to_string(), mar_budgets);

        let mar_result = calculate_rollover_for_month(
            &transactions,
            &archived,
            &all_budgets,
            None,
            &inflow_categories,
            &schedules,
            "2026-03",
        );
        let apr_result = calculate_rollover_for_month(
            &transactions,
            &archived,
            &all_budgets,
            None,
            &inflow_categories,
            &schedules,
            "2026-04",
        );

        assert_eq!(
            mar_result.rollovers.get("TestCat").copied(),
            Some(Decimal::from(100)),
            "Mar rollover should be 100 (budgeted in Feb)"
        );
        assert_eq!(
            apr_result.rollovers.get("TestCat").copied(),
            Some(Decimal::from(100)),
            "Apr rollover should be 100 (100 from Feb + 100 from Mar - 100 scheduled due)"
        );
    }

    #[test]
    fn test_inflow_categories_reset_rollover() {
        let transactions: Vec<Transaction> = vec![];
        let archived: Vec<String> = vec![];
        let inflow_categories = vec!["IncomeCat".to_string()];
        let schedules: Vec<ScheduledTransaction> = vec![];

        let mut all_budgets: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
        let mut feb_budgets: HashMap<String, Decimal> = HashMap::new();
        feb_budgets.insert("IncomeCat".to_string(), Decimal::from(100));
        all_budgets.insert("2026-02".to_string(), feb_budgets);

        let mut mar_budgets: HashMap<String, Decimal> = HashMap::new();
        mar_budgets.insert("IncomeCat".to_string(), Decimal::from(100));
        all_budgets.insert("2026-03".to_string(), mar_budgets);

        let mar_result = calculate_rollover_for_month(
            &transactions,
            &archived,
            &all_budgets,
            None,
            &inflow_categories,
            &schedules,
            "2026-03",
        );
        let apr_result = calculate_rollover_for_month(
            &transactions,
            &archived,
            &all_budgets,
            None,
            &inflow_categories,
            &schedules,
            "2026-04",
        );

        assert_eq!(
            mar_result.rollovers.get("IncomeCat").copied(),
            Some(Decimal::ZERO),
            "Mar rollover should be 0 (inflow category resets)"
        );
        assert_eq!(
            apr_result.rollovers.get("IncomeCat").copied(),
            Some(Decimal::ZERO),
            "Apr rollover should be 0 (inflow category resets)"
        );
    }
}
