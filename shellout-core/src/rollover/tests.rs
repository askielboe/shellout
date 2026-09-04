use super::*;
use crate::models::Recurrence;

fn budgets(entries: &[(&str, &str, i64)]) -> HashMap<String, HashMap<String, Decimal>> {
    let mut budgets = HashMap::new();
    for (month, category, amount) in entries {
        budgets
            .entry((*month).to_string())
            .or_insert_with(HashMap::new)
            .insert((*category).to_string(), Decimal::from(*amount));
    }
    budgets
}

fn calculate(
    budgets: &HashMap<String, HashMap<String, Decimal>>,
    inflow_categories: &[String],
    schedules: &[ScheduledTransaction],
    month: &str,
) -> RolloverResult {
    calculate_rollover_for_month(&[], &[], budgets, None, inflow_categories, schedules, month)
}

#[test]
fn budgets_accumulate_across_months() {
    let budgets = budgets(&[("2026-02", "TestCat", 100), ("2026-03", "TestCat", 100)]);

    for (month, expected) in [("2026-02", 0), ("2026-03", 100), ("2026-04", 200)] {
        assert_eq!(
            calculate(&budgets, &[], &[], month)
                .rollovers
                .get("TestCat")
                .copied(),
            Some(Decimal::from(expected))
        );
    }
}

#[test]
fn scheduled_due_consumes_accumulated_budget() {
    let budgets = budgets(&[("2026-02", "TestCat", 100), ("2026-03", "TestCat", 100)]);
    let schedules = [ScheduledTransaction {
        id: "test".to_string(),
        description: "Test Payment".to_string(),
        category: "TestCat".to_string(),
        amount: Decimal::from(-100),
        currency: "DKK".to_string(),
        recurrence: Recurrence::Monthly(1),
        next_date: "2026-03-01".to_string(),
        created_at: "2026-01-01".to_string(),
    }];

    assert_eq!(
        calculate(&budgets, &[], &schedules, "2026-03")
            .rollovers
            .get("TestCat")
            .copied(),
        Some(Decimal::from(100))
    );
    assert_eq!(
        calculate(&budgets, &[], &schedules, "2026-04")
            .rollovers
            .get("TestCat")
            .copied(),
        Some(Decimal::from(100))
    );
}

#[test]
fn inflow_categories_do_not_roll_over() {
    let budgets = budgets(&[("2026-02", "IncomeCat", 100), ("2026-03", "IncomeCat", 100)]);
    let inflow = ["IncomeCat".to_string()];

    for month in ["2026-03", "2026-04"] {
        assert_eq!(
            calculate(&budgets, &inflow, &[], month)
                .rollovers
                .get("IncomeCat")
                .copied(),
            Some(Decimal::ZERO)
        );
    }
}
