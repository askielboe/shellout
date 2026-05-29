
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
    let result =
        calculate_scheduled_savings_needed(&schedules, "Bills", "2025-03", dec!(200), "2025-03");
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
    let result =
        calculate_scheduled_savings_needed(&schedules, "Bills", "2025-03", dec!(300), "2025-03");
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
    let result =
        calculate_scheduled_savings_needed(&schedules, "Bills", "2025-03", dec!(500), "2025-03");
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

use crate::models::{Recurrence, Transaction};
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
        notes: None,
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
