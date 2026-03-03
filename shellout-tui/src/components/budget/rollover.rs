// Re-export from shellout-core (used by other modules and tests)
#[allow(unused_imports)]
pub use shellout_core::rollover::RolloverResult;
pub use shellout_core::rollover::calculate_rollover_for_month;

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::HashMap;

    use rust_decimal::Decimal;

    use crate::models::{ScheduledTransaction, Transaction};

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
