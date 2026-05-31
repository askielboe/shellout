use super::*;
use crate::components::budget::calculations::extract_month;
use crate::test_utils::TestTransaction;
use rust_decimal_macros::dec;

fn tx(account: &str, date: &str, category: &str, amount: Decimal) -> Transaction {
    TestTransaction::new()
        .account(account)
        .date(date)
        .category(category)
        .amount(amount)
        .build()
}

#[test]
fn test_extract_month() {
    assert_eq!(extract_month("2025-01-15"), "2025-01");
    assert_eq!(extract_month("2024-12-31T23:59:59"), "2024-12");
    assert_eq!(extract_month("2025"), "");
    assert_eq!(extract_month(""), "");
}

#[test]
fn test_category_sum_net() {
    let cs = CategorySum {
        category: "Food".to_string(),
        rollover: dec!(100),
        inflow: dec!(500),
        outflow: dec!(300),
        budget: Some(dec!(200)),
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    assert_eq!(cs.net(), dec!(200));
}

#[test]
fn test_category_sum_obligations() {
    let cs = CategorySum {
        category: "Entertainment".to_string(),
        rollover: dec!(100),
        inflow: Decimal::ZERO,
        outflow: dec!(15),
        budget: Some(dec!(200)),
        avg_12m_spending: None,
        scheduled_due: dec!(15),
        scheduled_savings_needed: dec!(30),
        scheduled_savings_accumulated: dec!(50),
        target_needed: dec!(100),
        all_cleared: false,
    };
    // obligations = scheduled_due + scheduled_savings_needed + scheduled_savings_accumulated + target_needed
    // = 15 + 30 + 50 + 100 = 195
    assert_eq!(cs.obligations(), dec!(195));
}

#[test]
fn test_category_sum_available() {
    let cs = CategorySum {
        category: "Entertainment".to_string(),
        rollover: Decimal::ZERO,
        inflow: Decimal::ZERO,
        outflow: dec!(15),
        budget: Some(dec!(200)),
        avg_12m_spending: None,
        scheduled_due: dec!(15),
        scheduled_savings_needed: dec!(30),
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: dec!(100),
        all_cleared: false,
    };
    // balance = 0 + (0 - 15) + 200 = 185
    // obligations = 15 + 30 + 0 + 100 = 145
    // available = 185 - 145 = 40
    assert_eq!(cs.available(), dec!(40));
}

#[test]
fn test_category_sum_available_negative_when_balance_negative() {
    let cs = CategorySum {
        category: "Entertainment".to_string(),
        rollover: Decimal::ZERO,
        inflow: Decimal::ZERO,
        outflow: dec!(100),
        budget: Some(dec!(50)),
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: dec!(100),
        all_cleared: false,
    };
    // balance = rollover + net + budget = 0 + (-100) + 50 = -50
    // Since balance is negative, available returns the negative balance
    assert_eq!(cs.available(), dec!(-50));
}

#[test]
fn test_category_sum_available_includes_rollover() {
    let cs = CategorySum {
        category: "Savings".to_string(),
        rollover: dec!(200),
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: Some(dec!(50)),
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: dec!(100),
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // balance = rollover + net + budget = 200 + 0 + 50 = 250
    // obligations = 100
    // available = max(0, 250 - 100) = 150
    assert_eq!(cs.available(), dec!(150));
}

#[test]
fn test_category_sum_needed_with_scheduled() {
    let cs = CategorySum {
        category: "Food".to_string(),
        rollover: Decimal::ZERO,
        inflow: Decimal::ZERO,
        outflow: dec!(100),
        budget: Some(dec!(80)),
        avg_12m_spending: None,
        scheduled_due: dec!(50),
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    assert_eq!(cs.needed(), dec!(150));
}

#[test]
fn test_category_sum_needed_zero_when_covered() {
    let cs = CategorySum {
        category: "Food".to_string(),
        rollover: Decimal::ZERO,
        inflow: dec!(150),
        outflow: dec!(100),
        budget: None,
        avg_12m_spending: None,
        scheduled_due: dec!(50),
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    assert_eq!(cs.needed(), Decimal::ZERO);
}

#[test]
fn test_category_sum_needed_uses_max_of_due_and_savings() {
    // When both scheduled_due and savings exist, needed is the MAX (not sum)
    // because budgeting for the larger covers both requirements
    let cs = CategorySum {
        category: "Food".to_string(),
        rollover: Decimal::ZERO,
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: None,
        avg_12m_spending: None,
        scheduled_due: dec!(100),           // uncovered_due = 100
        scheduled_savings_needed: dec!(50), // savings_need = 80
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: dec!(30),
        all_cleared: false,
    };
    // needed = max(100, 80) = 100
    // With budget=100: balance=100>=100 (not red), contribution=100>=80 (green)
    assert_eq!(cs.needed(), dec!(100));
}

#[test]
fn test_category_sum_needed_positive_activity_reduces_savings_need() {
    // Positive net activity reduces the budget needed for savings
    let cs = CategorySum {
        category: "Food".to_string(),
        rollover: Decimal::ZERO,
        inflow: dec!(80),
        outflow: dec!(30), // net = 50
        budget: None,
        avg_12m_spending: None,
        scheduled_due: dec!(100), // uncovered_due = (100 - 50) = 50
        scheduled_savings_needed: dec!(50), // savings_need = 80
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: dec!(30),
        all_cleared: false,
    };
    // needed_for_savings = (80 - 50) = 30
    // needed = max(50, 30) = 50
    // With budget=50: balance=100>=100 (not red), contribution=100>=80 (green)
    assert_eq!(cs.needed(), dec!(50));
}

#[test]
fn test_category_sum_needed_negative_activity_increases_savings_need() {
    // Bug fix: negative net activity should INCREASE needed to compensate
    // because status check uses budget + net, not just budget
    let cs = CategorySum {
        category: "Insurance".to_string(),
        rollover: dec!(100), // Previous month's savings
        inflow: Decimal::ZERO,
        outflow: dec!(50), // Spent $50 this month, net = -50
        budget: None,
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: dec!(100), // Need to save $100 this month
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // Without fix: needed = 100 (not accounting for -50 net)
    // With fix: needed_for_savings = 100 - (-50) = 150
    // needed = max(0, 150) = 150
    // With budget=150: contribution = 150 + (-50) = 100 >= 100 (green)
    assert_eq!(cs.needed(), dec!(150));

    // Verify the fix: budgeting the needed amount should make status green
    let cs_with_budget = CategorySum {
        budget: Some(dec!(150)),
        ..cs.clone()
    };
    assert_eq!(cs_with_budget.obligation_status(), ObligationStatus::Green);
}

#[test]
fn test_category_sum_needed_rollover_does_not_reduce_savings() {
    // Bug fix: rollover should NOT reduce needed for scheduled_savings_needed
    // because scheduled_savings_needed already accounts for accumulated savings
    let cs = CategorySum {
        category: "Insurance".to_string(),
        rollover: dec!(100), // Previous month's savings
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: None, // User hasn't budgeted this month yet
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: dec!(110), // Catch-up rate already accounts for rollover
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // needed should be 110 (the full savings requirement), not 10 (110 - 100)
    assert_eq!(cs.needed(), dec!(110));
}

#[test]
fn test_category_sum_needed_rollover_can_cover_scheduled_due() {
    // Rollover CAN cover scheduled_due (immediate payments)
    let cs = CategorySum {
        category: "Bills".to_string(),
        rollover: dec!(100),
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: None,
        avg_12m_spending: None,
        scheduled_due: dec!(50),            // Payment due this month
        scheduled_savings_needed: dec!(80), // Savings for future payment
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // Rollover covers scheduled_due (50), but needed still shows savings_needed (80)
    assert_eq!(cs.needed(), dec!(80));
}

#[test]
fn test_obligation_status_yellow_when_no_budget_for_savings() {
    // Even with rollover, status should be yellow if user hasn't budgeted for savings
    let cs = CategorySum {
        category: "Insurance".to_string(),
        rollover: dec!(100),
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: None, // No budget set
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: dec!(110),
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // Status should be yellow because savings_contribution (0) < savings_need (110)
    assert_eq!(cs.obligation_status(), ObligationStatus::Yellow);
}

#[test]
fn test_obligation_status_green_when_budget_covers_savings() {
    let cs = CategorySum {
        category: "Insurance".to_string(),
        rollover: dec!(100),
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: Some(dec!(110)), // Budget covers savings need
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: dec!(110),
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    assert_eq!(cs.obligation_status(), ObligationStatus::Green);
}

#[test]
fn test_obligation_status_red_when_cant_cover_due() {
    let cs = CategorySum {
        category: "Bills".to_string(),
        rollover: dec!(30),
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: Some(dec!(20)),
        avg_12m_spending: None,
        scheduled_due: dec!(100), // Payment due this month
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // balance = 30 + 0 + 20 = 50 < scheduled_due (100)
    assert_eq!(cs.obligation_status(), ObligationStatus::Red);
}

#[test]
fn test_budget_view_initialization() {
    let transactions = vec![
        tx("Checking", "2025-01-15", "Food", dec!(-50)),
        tx("Checking", "2025-02-15", "Food", dec!(-30)),
    ];

    let budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        vec![],
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    assert!(budget.months.contains(&"2025-01".to_string()));
    assert!(budget.months.contains(&"2025-02".to_string()));
    assert!(budget.months.len() > 2);
    assert_eq!(budget.selected_month(), &budget.current_month);
    assert_eq!(budget.items.len(), 1);
}

#[test]
fn test_budget_view_month_navigation() {
    let transactions = vec![
        tx("Checking", "2025-01-15", "Food", dec!(-50)),
        tx("Checking", "2025-02-15", "Food", dec!(-30)),
        tx("Checking", "2025-03-15", "Food", dec!(-20)),
    ];

    let mut budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        vec![],
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    let start_idx = budget.selected_month_idx;
    let start_month = budget.selected_month().to_string();

    budget.next_month(&transactions, &[]);
    assert_eq!(budget.selected_month_idx, start_idx + 1);

    budget.previous_month(&transactions, &[]);
    assert_eq!(budget.selected_month(), start_month);

    budget.previous_month(&transactions, &[]);
    if start_idx > 0 {
        assert_eq!(budget.selected_month_idx, start_idx - 1);
    }
}

#[test]
fn test_balance_includes_rollover_net_and_budget() {
    let cs = CategorySum {
        category: "Food".to_string(),
        rollover: dec!(50),
        inflow: Decimal::ZERO,
        outflow: dec!(30),
        budget: Some(dec!(100)),
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    assert_eq!(cs.balance(), dec!(120));
}

#[test]
fn test_balance_with_negative_rollover() {
    let cs = CategorySum {
        category: "Food".to_string(),
        rollover: dec!(-20),
        inflow: Decimal::ZERO,
        outflow: dec!(30),
        budget: Some(dec!(100)),
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    assert_eq!(cs.balance(), dec!(50));
}

#[test]
fn test_balance_with_no_budget() {
    let cs = CategorySum {
        category: "Food".to_string(),
        rollover: dec!(50),
        inflow: Decimal::ZERO,
        outflow: dec!(100),
        budget: None,
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    assert_eq!(cs.balance(), dec!(-50));
}

#[test]
fn test_aggregate_category_sums_empty() {
    let sums: Vec<&CategorySum> = vec![];
    let result = aggregate_category_sums(&sums);
    assert_eq!(result.rollover, Decimal::ZERO);
    assert_eq!(result.inflow, Decimal::ZERO);
    assert_eq!(result.outflow, Decimal::ZERO);
    assert_eq!(result.budget, None);
    assert!(result.all_cleared);
}

#[test]
fn test_aggregate_category_sums_multiple() {
    let sum1 = CategorySum {
        category: "Food".to_string(),
        rollover: dec!(100),
        inflow: dec!(50),
        outflow: dec!(30),
        budget: Some(dec!(200)),
        avg_12m_spending: None,
        scheduled_due: dec!(10),
        scheduled_savings_needed: dec!(20),
        scheduled_savings_accumulated: dec!(40),
        target_needed: dec!(30),
        all_cleared: true,
    };
    let sum2 = CategorySum {
        category: "Transport".to_string(),
        rollover: dec!(50),
        inflow: dec!(25),
        outflow: dec!(15),
        budget: Some(dec!(100)),
        avg_12m_spending: None,
        scheduled_due: dec!(5),
        scheduled_savings_needed: dec!(10),
        scheduled_savings_accumulated: dec!(20),
        target_needed: dec!(15),
        all_cleared: false,
    };
    let sums = vec![&sum1, &sum2];
    let result = aggregate_category_sums(&sums);
    assert_eq!(result.rollover, dec!(150));
    assert_eq!(result.inflow, dec!(75));
    assert_eq!(result.outflow, dec!(45));
    assert_eq!(result.budget, Some(dec!(300)));
    assert_eq!(result.scheduled_due, dec!(15));
    assert_eq!(result.scheduled_savings_accumulated, dec!(60));
    assert!(!result.all_cleared);
}

#[test]
fn test_calculate_cleared_accounts_all_cleared() {
    let transactions = vec![
        TestTransaction::new()
            .account("Checking")
            .date("2025-01-15")
            .amount(dec!(-50))
            .cleared(true)
            .build(),
        TestTransaction::new()
            .account("Checking")
            .date("2025-01-20")
            .amount(dec!(-30))
            .cleared(true)
            .build(),
    ];
    let accounts = vec!["Checking".to_string()];
    let result = calculate_cleared_accounts(&transactions, &accounts, None);
    assert!(result.contains("Checking"));
}

#[test]
fn test_calculate_cleared_accounts_some_uncleared() {
    let transactions = vec![
        TestTransaction::new()
            .account("Checking")
            .date("2025-01-15")
            .amount(dec!(-50))
            .cleared(true)
            .build(),
        TestTransaction::new()
            .account("Checking")
            .date("2025-01-20")
            .amount(dec!(-30))
            .cleared(false)
            .build(),
    ];
    let accounts = vec!["Checking".to_string()];
    let result = calculate_cleared_accounts(&transactions, &accounts, None);
    assert!(!result.contains("Checking"));
}

#[test]
fn test_calculate_cleared_accounts_approved_transaction() {
    let transactions = vec![
        TestTransaction::new()
            .account("Checking")
            .date("2025-01-15")
            .amount(dec!(-50))
            .cleared(true)
            .build(),
    ];
    let accounts = vec!["Checking".to_string()];
    let result = calculate_cleared_accounts(&transactions, &accounts, None);
    assert!(result.contains("Checking"));
}

#[test]
fn test_calculate_cleared_accounts_no_transactions() {
    let transactions: Vec<Transaction> = vec![];
    let accounts = vec!["Checking".to_string()];
    let result = calculate_cleared_accounts(&transactions, &accounts, None);
    assert!(!result.contains("Checking"));
}

#[test]
fn test_calculate_cleared_accounts_respects_budget_start_date() {
    let transactions = vec![
        TestTransaction::new()
            .account("Checking")
            .date("2024-12-15")
            .amount(dec!(-50))
            .cleared(false)
            .build(),
        TestTransaction::new()
            .account("Checking")
            .date("2025-01-20")
            .amount(dec!(-30))
            .cleared(true)
            .build(),
    ];
    let accounts = vec!["Checking".to_string()];
    let result = calculate_cleared_accounts(&transactions, &accounts, Some("2025-01-01"));
    assert!(result.contains("Checking"));
}

#[test]
fn test_calculate_cleared_accounts_multiple_accounts() {
    let transactions = vec![
        TestTransaction::new()
            .account("Checking")
            .date("2025-01-15")
            .amount(dec!(-50))
            .cleared(true)
            .build(),
        TestTransaction::new()
            .account("Savings")
            .date("2025-01-20")
            .amount(dec!(-30))
            .cleared(false)
            .build(),
    ];
    let accounts = vec!["Checking".to_string(), "Savings".to_string()];
    let result = calculate_cleared_accounts(&transactions, &accounts, None);
    assert!(result.contains("Checking"));
    assert!(!result.contains("Savings"));
}

#[test]
fn test_stats_independent_of_folded_headers() {
    let transactions = vec![
        tx("Checking", "2025-01-10", "Groceries", dec!(-100)),
        tx("Checking", "2025-01-15", "Restaurants", dec!(-50)),
        tx("Checking", "2025-01-20", "Transport", dec!(-30)),
    ];

    let category_order = vec![
        "=Food".to_string(),
        "Groceries".to_string(),
        "Restaurants".to_string(),
        "=Other".to_string(),
        "Transport".to_string(),
    ];

    let mut budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        category_order,
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );
    budget.go_to_month("2025-01", &transactions, &[]);

    let stats_before: Decimal = budget.all_category_sums.iter().map(|cs| cs.net()).sum();

    budget.toggle_fold("Food", &transactions, &[]);

    let stats_after: Decimal = budget.all_category_sums.iter().map(|cs| cs.net()).sum();

    assert_eq!(stats_before, stats_after);
    assert_eq!(stats_after, dec!(-180));
}

#[test]
fn test_refresh_data_preserves_ui_state() {
    let transactions = vec![
        tx("Bank", "2025-01-15", "Groceries", dec!(-50)),
        tx("Bank", "2025-01-20", "Transport", dec!(-30)),
        tx("Bank", "2025-02-10", "Groceries", dec!(-60)),
    ];

    let category_order = vec![
        "=Food".to_string(),
        "Groceries".to_string(),
        "=Other".to_string(),
        "Transport".to_string(),
    ];

    let mut budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        category_order.clone(),
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    budget.go_to_month("2025-01", &transactions, &[]);
    budget.table_state.select(Some(2));
    budget.toggle_fold("Food", &transactions, &[]);

    let selected_before = budget.table_state.selected();
    let folded_before = budget.folded_headers.clone();
    let month_before = budget.selected_month().to_string();

    budget.refresh_data(
        &transactions,
        &[],
        &[],
        HashMap::new(),
        vec![],
        vec![],
        None,
    );

    assert_eq!(budget.selected_month(), month_before);
    assert_eq!(budget.folded_headers, folded_before);
    assert!(budget.table_state.selected().is_some());
    let selected_after = budget.table_state.selected().unwrap();
    assert!(
        selected_after <= budget.items.len().saturating_sub(1),
        "Selected row should be clamped to valid range"
    );
    if budget.items.len() > 2 {
        assert_eq!(
            budget.table_state.selected(),
            selected_before,
            "Selected row should be preserved when items count allows"
        );
    }
}

#[test]
fn test_update_filter_preserves_selection_when_clearing() {
    let transactions = vec![
        tx("Checking", "2025-01-15", "Food", dec!(-50)),
        tx("Checking", "2025-01-20", "Transport", dec!(-30)),
        tx("Checking", "2025-01-25", "Utilities", dec!(-100)),
    ];

    let mut budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        vec![],
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    // Find the index of Transport in items (categories are sorted by spending)
    let transport_idx = budget
        .items
        .iter()
        .position(|item| matches!(item, BudgetItem::Category(cs) if cs.category == "Transport"))
        .unwrap();

    // Select Transport
    budget.table_state.select(Some(transport_idx));
    let selected_before = budget.table_state.selected();

    // Apply a filter that includes Transport
    budget.filter.activate();
    budget.filter.input.text = "Transport".to_string();
    budget.update_filter();

    // Clear the filter
    budget.filter.deactivate();
    budget.update_filter();

    // Selection should be preserved
    assert_eq!(budget.table_state.selected(), selected_before);
}

#[test]
fn test_set_budget_updates_items_and_all_category_sums() {
    let transactions = vec![
        tx("Checking", "2025-01-15", "Food", dec!(-50)),
        tx("Checking", "2025-01-20", "Transport", dec!(-30)),
    ];

    let mut budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        vec![],
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    budget.go_to_month("2025-01", &transactions, &[]);

    let item_budget_before = budget
        .items
        .iter()
        .find_map(|item| match item {
            BudgetItem::Category(cs) if cs.category == "Food" => Some(cs.budget),
            _ => None,
        })
        .flatten();

    let all_sums_budget_before = budget
        .all_category_sums
        .iter()
        .find(|cs| cs.category == "Food")
        .and_then(|cs| cs.budget);

    assert_eq!(item_budget_before, None);
    assert_eq!(all_sums_budget_before, None);

    budget.set_budget("Food", dec!(200), &transactions, &[]);

    let item_budget_after = budget
        .items
        .iter()
        .find_map(|item| match item {
            BudgetItem::Category(cs) if cs.category == "Food" => Some(cs.budget),
            _ => None,
        })
        .flatten();

    let all_sums_budget_after = budget
        .all_category_sums
        .iter()
        .find(|cs| cs.category == "Food")
        .and_then(|cs| cs.budget);

    assert_eq!(
        item_budget_after,
        Some(dec!(200)),
        "items should be updated"
    );
    assert_eq!(
        all_sums_budget_after,
        Some(dec!(200)),
        "all_category_sums should be updated for stats row"
    );
}

#[test]
fn test_clear_budget_updates_items_and_all_category_sums() {
    let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-50))];

    let mut budgets = HashMap::new();
    let mut month_budgets = HashMap::new();
    month_budgets.insert("Food".to_string(), dec!(200));
    budgets.insert("2025-01".to_string(), month_budgets);

    let mut budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        vec![],
        budgets,
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    budget.go_to_month("2025-01", &transactions, &[]);

    let item_budget_before = budget
        .items
        .iter()
        .find_map(|item| match item {
            BudgetItem::Category(cs) if cs.category == "Food" => Some(cs.budget),
            _ => None,
        })
        .flatten();

    let all_sums_budget_before = budget
        .all_category_sums
        .iter()
        .find(|cs| cs.category == "Food")
        .and_then(|cs| cs.budget);

    assert_eq!(item_budget_before, Some(dec!(200)));
    assert_eq!(all_sums_budget_before, Some(dec!(200)));

    budget.clear_budget("Food", &transactions, &[]);

    let item_budget_after = budget
        .items
        .iter()
        .find_map(|item| match item {
            BudgetItem::Category(cs) if cs.category == "Food" => Some(cs.budget),
            _ => None,
        })
        .flatten();

    let all_sums_budget_after = budget
        .all_category_sums
        .iter()
        .find(|cs| cs.category == "Food")
        .and_then(|cs| cs.budget);

    assert_eq!(item_budget_after, None, "items should be cleared");
    assert_eq!(
        all_sums_budget_after, None,
        "all_category_sums should be cleared for stats row"
    );
}

#[test]
fn test_assigned_last_month_uses_calendar_month() {
    let transactions = vec![
        tx("Checking", "2025-01-15", "Food", dec!(-50)),
        tx("Checking", "2025-03-15", "Food", dec!(-30)),
    ];

    let mut all_budgets = HashMap::new();
    let mut feb_budgets = HashMap::new();
    feb_budgets.insert("Food".to_string(), dec!(200));
    feb_budgets.insert("Transport".to_string(), dec!(100));
    all_budgets.insert("2025-02".to_string(), feb_budgets);

    let mut budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        vec![],
        all_budgets,
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    budget.go_to_month("2025-03", &transactions, &[]);
    assert_eq!(budget.selected_month(), "2025-03");

    let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::AssignedLastMonth);

    assert_eq!(assignments.len(), 2);
    assert!(
        assignments
            .iter()
            .any(|(cat, amt)| cat == "Food" && *amt == dec!(200))
    );
    assert!(
        assignments
            .iter()
            .any(|(cat, amt)| cat == "Transport" && *amt == dec!(100))
    );
}

#[test]
fn test_assigned_last_month_returns_empty_for_invalid_month() {
    let transactions = vec![tx("Checking", "2025-01-15", "Food", dec!(-50))];

    let budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        vec![],
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    let assignments = budget.get_bulk_budget_assignments(BulkBudgetOption::AssignedLastMonth);
    assert!(assignments.is_empty());
}

#[test]
fn test_move_down_past_folded_header() {
    let transactions = vec![
        tx("Bank", "2025-01-10", "Cat1", dec!(-10)),
        tx("Bank", "2025-01-11", "Groceries", dec!(-50)),
        tx("Bank", "2025-01-12", "Restaurants", dec!(-30)),
    ];

    let category_order = vec![
        "Cat1".to_string(),
        "=Food".to_string(),
        "Groceries".to_string(),
        "Restaurants".to_string(),
    ];

    let mut budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        category_order,
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec!["Food".to_string()],
        vec![],
        vec![],
        None,
    );

    budget.go_to_month("2025-01", &transactions, &[]);
    budget.table_state.select(Some(0));

    assert_eq!(
        budget.category_order,
        vec!["Cat1", "=Food", "Groceries", "Restaurants"]
    );

    budget.move_down(&transactions, &[]);

    assert_eq!(
        budget.category_order,
        vec!["=Food", "Groceries", "Restaurants", "Cat1"]
    );
}

#[test]
fn test_move_up_past_unfolded_header_still_swaps() {
    let transactions = vec![
        tx("Bank", "2025-01-10", "Cat1", dec!(-10)),
        tx("Bank", "2025-01-11", "Cat2", dec!(-20)),
        tx("Bank", "2025-01-12", "Groceries", dec!(-50)),
    ];

    let category_order = vec![
        "=Food".to_string(),
        "Groceries".to_string(),
        "=Other".to_string(),
        "Cat1".to_string(),
        "Cat2".to_string(),
    ];

    let mut budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        category_order,
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec!["Food".to_string()],
        vec![],
        vec![],
        None,
    );

    budget.go_to_month("2025-01", &transactions, &[]);
    budget.table_state.select(Some(2));

    assert_eq!(
        budget.category_order,
        vec!["=Food", "Groceries", "=Other", "Cat1", "Cat2"]
    );

    budget.move_up(&transactions, &[]);

    assert_eq!(
        budget.category_order,
        vec!["=Food", "Groceries", "Cat1", "=Other", "Cat2"]
    );
}

#[test]
fn test_move_down_past_unfolded_header_still_swaps() {
    let transactions = vec![
        tx("Bank", "2025-01-10", "Cat1", dec!(-10)),
        tx("Bank", "2025-01-11", "Groceries", dec!(-50)),
    ];

    let category_order = vec![
        "Cat1".to_string(),
        "=Food".to_string(),
        "Groceries".to_string(),
    ];

    let mut budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        category_order,
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    budget.go_to_month("2025-01", &transactions, &[]);
    budget.table_state.select(Some(0));

    budget.move_down(&transactions, &[]);

    assert_eq!(budget.category_order, vec!["=Food", "Cat1", "Groceries"]);
}

#[test]
fn test_categories_under_header_returns_categories_in_order() {
    let transactions = vec![
        tx("Checking", "2025-01-15", "Groceries", dec!(-50)),
        tx("Checking", "2025-01-20", "Restaurants", dec!(-30)),
    ];
    let category_order = vec![
        "=Food".to_string(),
        "Groceries".to_string(),
        "Restaurants".to_string(),
        "=Transport".to_string(),
        "Gas".to_string(),
    ];

    let budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        category_order,
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    let cats = budget.categories_under_header("Food");
    assert_eq!(cats, vec!["Groceries", "Restaurants"]);

    let cats = budget.categories_under_header("Transport");
    assert_eq!(cats, vec!["Gas"]);
}

#[test]
fn test_categories_under_header_excludes_hidden_and_ignored() {
    let transactions = vec![
        tx("Checking", "2025-01-15", "Groceries", dec!(-50)),
        tx("Checking", "2025-01-20", "Restaurants", dec!(-30)),
        tx("Checking", "2025-01-25", "Alcohol", dec!(-20)),
    ];
    let category_order = vec![
        "=Food".to_string(),
        "Groceries".to_string(),
        "Restaurants".to_string(),
        "Alcohol".to_string(),
    ];

    let budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        category_order,
        HashMap::new(),
        vec!["Restaurants".to_string()], // hidden
        vec!["Alcohol".to_string()],     // ignored
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    let cats = budget.categories_under_header("Food");
    assert_eq!(cats, vec!["Groceries"]);
}

#[test]
fn test_categories_under_header_empty_for_unknown_header() {
    let transactions = vec![tx("Checking", "2025-01-15", "Groceries", dec!(-50))];
    let category_order = vec!["=Food".to_string(), "Groceries".to_string()];

    let budget = BudgetView::new(
        &transactions,
        &[],
        &[],
        category_order,
        HashMap::new(),
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        None,
    );

    let cats = budget.categories_under_header("Unknown");
    assert!(cats.is_empty());
}

// Integration tests for obligation budget calculations
// These test the fix for the issue where budgeting towards obligations in future months
// would incorrectly show the budgeted amount as available instead of reserving it.

#[test]
fn test_available_zero_when_budget_equals_obligation() {
    // When you budget exactly what's needed for an obligation, available should be 0
    let cs = CategorySum {
        category: "Insurance".to_string(),
        rollover: Decimal::ZERO,
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: Some(dec!(100)),
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: dec!(100),
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // balance = 0 + 0 + 100 = 100
    // obligations = 0 + 100 + 0 + 0 = 100
    // available = 100 - 100 = 0
    assert_eq!(cs.available(), Decimal::ZERO);
}

#[test]
fn test_available_with_accumulated_savings_reserved() {
    // When you have rollover from previous months' budgeting toward an obligation,
    // that rollover should be reserved (not shown as available)
    let cs = CategorySum {
        category: "Insurance".to_string(),
        rollover: dec!(600), // Saved from previous months
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: Some(dec!(100)), // This month's budget
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: dec!(100), // Monthly savings rate needed
        scheduled_savings_accumulated: dec!(600), // Rollover reserved for obligation
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // balance = 600 + 0 + 100 = 700
    // obligations = 0 + 100 + 600 + 0 = 700
    // available = 700 - 700 = 0
    assert_eq!(cs.available(), Decimal::ZERO);
}

#[test]
fn test_available_with_excess_beyond_obligation() {
    // When you have more balance than obligations, the excess should be available
    let cs = CategorySum {
        category: "Insurance".to_string(),
        rollover: dec!(600),
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: Some(dec!(200)), // Budget more than needed
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: dec!(100),
        scheduled_savings_accumulated: dec!(600),
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // balance = 600 + 0 + 200 = 800
    // obligations = 0 + 100 + 600 + 0 = 700
    // available = 800 - 700 = 100
    assert_eq!(cs.available(), dec!(100));
}

#[test]
fn test_obligations_includes_all_components() {
    // Obligations should include scheduled_due + scheduled_savings_needed +
    // scheduled_savings_accumulated + target_needed
    let cs = CategorySum {
        category: "Test".to_string(),
        rollover: dec!(1000),
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: Some(dec!(100)),
        avg_12m_spending: None,
        scheduled_due: dec!(50),                  // Payment due this month
        scheduled_savings_needed: dec!(100),      // Monthly savings rate
        scheduled_savings_accumulated: dec!(400), // Accumulated savings reserved
        target_needed: dec!(25),                  // Target savings
        all_cleared: false,
    };
    // obligations = 50 + 100 + 400 + 25 = 575
    assert_eq!(cs.obligations(), dec!(575));
    // balance = 1000 + 0 + 100 = 1100
    // available = 1100 - 575 = 525
    assert_eq!(cs.available(), dec!(525));
}

#[test]
fn test_no_accumulated_when_no_obligation() {
    // When there's no scheduled obligation, accumulated should be 0
    // and rollover should be fully available
    let cs = CategorySum {
        category: "Food".to_string(),
        rollover: dec!(200),
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: Some(dec!(300)),
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // balance = 200 + 0 + 300 = 500
    // obligations = 0
    // available = 500
    assert_eq!(cs.available(), dec!(500));
}

#[test]
fn test_accumulated_capped_at_obligation_total() {
    // The accumulated amount should only be as much as needed for the obligation
    // If you have more rollover than the total obligation, only the needed amount
    // is reserved in scheduled_savings_accumulated
    //
    // Example: $1200 yearly payment due in 6 months
    // - You've saved $700 (rollover)
    // - Obligation total = $1200
    // - accumulated should be capped at remaining = $1200 - 0 = $1200
    // But if calculation passes accumulated_savings = $700 to the function,
    // it will cap at min(700, 1200) = $700
    let cs = CategorySum {
        category: "Insurance".to_string(),
        rollover: dec!(700),
        inflow: Decimal::ZERO,
        outflow: Decimal::ZERO,
        budget: Some(dec!(100)),
        avg_12m_spending: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: dec!(83.33), // (1200 - 700) / 6 months
        scheduled_savings_accumulated: dec!(700), // All rollover is for the obligation
        target_needed: Decimal::ZERO,
        all_cleared: false,
    };
    // balance = 700 + 0 + 100 = 800
    // obligations = 0 + 83.33 + 700 + 0 = 783.33
    // available = 800 - 783.33 = 16.67
    assert_eq!(cs.available(), dec!(16.67));
}

#[test]
fn test_format_decimal_compact_positive() {
    assert_eq!(format_decimal_compact(dec!(1200)), "   +1200");
    assert_eq!(format_decimal_compact(dec!(0)), "      +0");
    assert_eq!(format_decimal_compact(dec!(50)), "     +50");
    assert_eq!(format_decimal_compact(dec!(999999)), " +999999");
}

#[test]
fn test_format_decimal_compact_negative() {
    assert_eq!(format_decimal_compact(dec!(-500)), "    -500");
    assert_eq!(format_decimal_compact(dec!(-1)), "      -1");
    assert_eq!(format_decimal_compact(dec!(-123456)), " -123456");
}

#[test]
fn test_format_decimal_compact_rounds() {
    assert_eq!(format_decimal_compact(dec!(1200.75)), "   +1201");
    assert_eq!(format_decimal_compact(dec!(-500.25)), "    -500");
    assert_eq!(format_decimal_compact(dec!(0.49)), "      +0");
}

#[test]
fn test_format_decimal_compact_fixed_width() {
    // All outputs should be the same width (8 chars)
    let values = [
        dec!(0),
        dec!(1),
        dec!(-1),
        dec!(100),
        dec!(-999),
        dec!(12345),
        dec!(-99999),
    ];
    for v in values {
        assert_eq!(
            format_decimal_compact(v).len(),
            8,
            "Width mismatch for value {}",
            v
        );
    }
}

#[test]
fn test_format_decimal_compact_no_commas() {
    let result = format_decimal_compact(dec!(1000000));
    assert!(
        !result.contains(','),
        "Should not contain comma: {}",
        result
    );
}

#[test]
fn test_total_available_excludes_inflow_categories() {
    let normal_cs = CategorySum {
        category: "Food".to_string(),
        rollover: dec!(0),
        inflow: dec!(0),
        outflow: dec!(0),
        budget: Some(dec!(500)),
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
        avg_12m_spending: None,
    };
    let inflow_cs = CategorySum {
        category: "Salary".to_string(),
        rollover: dec!(0),
        inflow: dec!(3000),
        outflow: dec!(0),
        budget: None,
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
        avg_12m_spending: None,
    };

    let inflow_categories: Vec<String> = vec!["Salary".to_string()];
    let category_sums = vec![normal_cs, inflow_cs];

    let mut total_available = Decimal::ZERO;
    for cs in &category_sums {
        if !inflow_categories.contains(&cs.category) {
            let avail = cs.available();
            if avail > Decimal::ZERO {
                total_available += avail;
            }
        }
    }

    // Food: balance = 500, obligations = 0, available = 500
    assert_eq!(total_available, dec!(500));
}

#[test]
fn test_total_available_ignores_negative() {
    // outflow is positive (amount spent), net = 0 - 200 = -200
    let overspent = CategorySum {
        category: "Entertainment".to_string(),
        rollover: dec!(0),
        inflow: dec!(0),
        outflow: dec!(200),
        budget: Some(dec!(100)),
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
        avg_12m_spending: None,
    };

    let inflow_categories: Vec<String> = vec![];
    let category_sums = vec![overspent];

    let mut total_available = Decimal::ZERO;
    for cs in &category_sums {
        if !inflow_categories.contains(&cs.category) {
            let avail = cs.available();
            if avail > Decimal::ZERO {
                total_available += avail;
            }
        }
    }

    // balance = 0 + (-200) + 100 = -100, available = -100 (negative), skipped
    assert_eq!(total_available, Decimal::ZERO);
}

#[test]
fn test_total_available_sums_multiple_categories() {
    let cs1 = CategorySum {
        category: "Food".to_string(),
        rollover: dec!(0),
        inflow: dec!(0),
        outflow: dec!(50),
        budget: Some(dec!(300)),
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
        avg_12m_spending: None,
    };
    let cs2 = CategorySum {
        category: "Transport".to_string(),
        rollover: dec!(100),
        inflow: dec!(0),
        outflow: dec!(0),
        budget: Some(dec!(200)),
        scheduled_due: Decimal::ZERO,
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
        avg_12m_spending: None,
    };

    let inflow_categories: Vec<String> = vec![];
    let category_sums = vec![cs1, cs2];

    let mut total_available = Decimal::ZERO;
    for cs in &category_sums {
        if !inflow_categories.contains(&cs.category) {
            let avail = cs.available();
            if avail > Decimal::ZERO {
                total_available += avail;
            }
        }
    }

    // Food: balance = 250, available = 250
    // Transport: balance = 300, available = 300
    assert_eq!(total_available, dec!(550));
}

#[test]
fn test_total_available_excludes_obligations() {
    // available() subtracts obligations from balance
    let cs = CategorySum {
        category: "Rent".to_string(),
        rollover: dec!(0),
        inflow: dec!(0),
        outflow: dec!(0),
        budget: Some(dec!(1000)),
        scheduled_due: dec!(800),
        scheduled_savings_needed: Decimal::ZERO,
        scheduled_savings_accumulated: Decimal::ZERO,
        target_needed: Decimal::ZERO,
        all_cleared: false,
        avg_12m_spending: None,
    };

    let inflow_categories: Vec<String> = vec![];
    let category_sums = vec![cs];

    let mut total_available = Decimal::ZERO;
    for cs in &category_sums {
        if !inflow_categories.contains(&cs.category) {
            let avail = cs.available();
            if avail > Decimal::ZERO {
                total_available += avail;
            }
        }
    }

    // balance = 1000, obligations = 800, available = max(0, 1000 - 800) = 200
    assert_eq!(total_available, dec!(200));
}

#[test]
fn test_free_buffer_calculation() {
    // free_buffer = net_worth - total_available
    let net_worth = dec!(50000);
    let total_available = dec!(15000);
    let free_buffer = net_worth - total_available;
    assert_eq!(free_buffer, dec!(35000));
}

#[test]
fn test_free_buffer_negative_net_worth() {
    let net_worth = dec!(-5000);
    let total_available = dec!(0);
    let free_buffer = net_worth - total_available;
    assert_eq!(free_buffer, dec!(-5000));
}

#[test]
fn test_free_buffer_all_allocated() {
    // When everything is allocated, free_buffer is zero
    let net_worth = dec!(10000);
    let total_available = dec!(10000);
    let free_buffer = net_worth - total_available;
    assert_eq!(free_buffer, dec!(0));
}

#[test]
fn test_bar_fractions_clamped() {
    let target = dec!(100000);
    let net_worth = dec!(150000);
    let total_available = dec!(50000);
    let free_buffer = net_worth - total_available;

    let net_worth_fraction = (net_worth / target).min(Decimal::ONE).max(Decimal::ZERO);
    let free_fraction = (free_buffer / target).min(Decimal::ONE).max(Decimal::ZERO);

    assert_eq!(net_worth_fraction, Decimal::ONE);
    assert_eq!(free_fraction, Decimal::ONE);
}

#[test]
fn test_bar_fractions_zero_target() {
    let target = Decimal::ZERO;
    let net_worth_fraction = if target > Decimal::ZERO {
        (dec!(50000) / target).min(Decimal::ONE).max(Decimal::ZERO)
    } else {
        Decimal::ZERO
    };
    assert_eq!(net_worth_fraction, Decimal::ZERO);
}

#[test]
fn test_bar_fractions_negative_net_worth() {
    let target = dec!(100000);
    let net_worth = dec!(-5000);
    let total_available = Decimal::ZERO;
    let free_buffer = net_worth - total_available;

    let net_worth_fraction = (net_worth / target).min(Decimal::ONE).max(Decimal::ZERO);
    let free_fraction = (free_buffer / target).min(Decimal::ONE).max(Decimal::ZERO);

    assert_eq!(net_worth_fraction, Decimal::ZERO);
    assert_eq!(free_fraction, Decimal::ZERO);
}

#[test]
fn test_bar_cell_calculation() {
    let bar_width: usize = 30;
    let bar_dec = Decimal::new(bar_width as i64, 0);

    let net_worth_fraction = dec!(0.5);
    let free_fraction = dec!(0.3);

    let net_worth_cells = (net_worth_fraction * bar_dec)
        .to_usize()
        .unwrap_or(0)
        .min(bar_width);
    let free_cells = (free_fraction * bar_dec)
        .to_usize()
        .unwrap_or(0)
        .min(bar_width);
    let allocated_cells = net_worth_cells.saturating_sub(free_cells);
    let empty_cells = bar_width.saturating_sub(net_worth_cells);

    assert_eq!(net_worth_cells, 15);
    assert_eq!(free_cells, 9);
    assert_eq!(allocated_cells, 6);
    assert_eq!(empty_cells, 15);
    assert_eq!(free_cells + allocated_cells + empty_cells, bar_width);
}

#[test]
fn test_bar_cell_calculation_nothing_allocated() {
    // No budgeted categories -> all fill is free buffer
    let bar_width: usize = 30;
    let bar_dec = Decimal::new(bar_width as i64, 0);

    let net_worth_fraction = dec!(0.6);
    let free_fraction = dec!(0.6);

    let net_worth_cells = (net_worth_fraction * bar_dec)
        .to_usize()
        .unwrap_or(0)
        .min(bar_width);
    let free_cells = (free_fraction * bar_dec)
        .to_usize()
        .unwrap_or(0)
        .min(bar_width);
    let allocated_cells = net_worth_cells.saturating_sub(free_cells);
    let empty_cells = bar_width.saturating_sub(net_worth_cells);

    assert_eq!(net_worth_cells, 18);
    assert_eq!(free_cells, 18);
    assert_eq!(allocated_cells, 0);
    assert_eq!(empty_cells, 12);
    assert_eq!(free_cells + allocated_cells + empty_cells, bar_width);
}

#[test]
fn test_bar_cell_calculation_fully_allocated() {
    // All net worth is allocated -> free = 0, all fill is yellow
    let bar_width: usize = 30;
    let bar_dec = Decimal::new(bar_width as i64, 0);

    let net_worth_fraction = dec!(0.4);
    let free_fraction = Decimal::ZERO;

    let net_worth_cells = (net_worth_fraction * bar_dec)
        .to_usize()
        .unwrap_or(0)
        .min(bar_width);
    let free_cells = (free_fraction * bar_dec)
        .to_usize()
        .unwrap_or(0)
        .min(bar_width);
    let allocated_cells = net_worth_cells.saturating_sub(free_cells);
    let empty_cells = bar_width.saturating_sub(net_worth_cells);

    assert_eq!(net_worth_cells, 12);
    assert_eq!(free_cells, 0);
    assert_eq!(allocated_cells, 12);
    assert_eq!(empty_cells, 18);
    assert_eq!(free_cells + allocated_cells + empty_cells, bar_width);
}

#[test]
fn test_bar_cell_calculation_over_target() {
    // Net worth exceeds target -> full bar
    let bar_width: usize = 30;
    let bar_dec = Decimal::new(bar_width as i64, 0);

    let net_worth_fraction = Decimal::ONE;
    let free_fraction = Decimal::ONE;

    let net_worth_cells = (net_worth_fraction * bar_dec)
        .to_usize()
        .unwrap_or(0)
        .min(bar_width);
    let free_cells = (free_fraction * bar_dec)
        .to_usize()
        .unwrap_or(0)
        .min(bar_width);
    let allocated_cells = net_worth_cells.saturating_sub(free_cells);
    let empty_cells = bar_width.saturating_sub(net_worth_cells);

    assert_eq!(net_worth_cells, 30);
    assert_eq!(free_cells, 30);
    assert_eq!(allocated_cells, 0);
    assert_eq!(empty_cells, 0);
    assert_eq!(free_cells + allocated_cells + empty_cells, bar_width);
}

// ---- calculate_net_worth tests ----

// Net worth is computed from per-account current balances (the bank/Synci
// anchors) rolled back to a month's end by subtracting the amounts of later
// transactions, minus the amounts of `next_month`-flagged transactions dated in
// that month. It is order-independent: same-day transactions never change the
// result. These tests express that model directly.

/// An account with a current balance (the net-worth anchor).
fn acct(name: &str, balance: Decimal) -> Account {
    Account {
        name: name.to_string(),
        balance,
        currency: "DKK".to_string(),
    }
}

/// A plain transaction (id, account, date, signed amount).
fn nw_tx(id: &str, account: &str, date: &str, amount: Decimal) -> Transaction {
    TestTransaction::new()
        .id(id)
        .account(account)
        .date(date)
        .amount(amount)
        .build()
}

/// A `next_month`-flagged transaction.
fn nw_tx_nm(id: &str, account: &str, date: &str, amount: Decimal) -> Transaction {
    TestTransaction::new()
        .id(id)
        .account(account)
        .date(date)
        .amount(amount)
        .next_month(true)
        .build()
}

#[test]
fn test_net_worth_single_account() {
    let accounts = vec![acct("Checking", dec!(10000))];
    let txs = vec![nw_tx("1", "Checking", "2025-01-15", dec!(-100))];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(10000)
    );
}

#[test]
fn test_net_worth_multiple_accounts_sums_anchors() {
    let accounts = vec![
        acct("Checking", dec!(30000)),
        acct("Savings", dec!(20000)),
        acct("Credit Card", dec!(-5000)),
    ];
    let txs = vec![
        nw_tx("3", "Checking", "2025-01-20", dec!(0)),
        nw_tx("2", "Savings", "2025-01-15", dec!(0)),
        nw_tx("1", "Credit Card", "2025-01-10", dec!(0)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(45000)
    );
}

#[test]
fn test_net_worth_rolls_back_prior_month_via_later_amounts() {
    // Current balance 28000; a -2000 tx happened in February, so January's
    // end-of-month balance was 30000.
    let accounts = vec![acct("Checking", dec!(28000))];
    let txs = vec![
        nw_tx("2", "Checking", "2025-02-15", dec!(-2000)),
        nw_tx("1", "Checking", "2025-01-15", dec!(5000)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-02"),
        dec!(28000)
    );
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(30000)
    );
}

#[test]
fn test_net_worth_is_order_independent_for_same_date() {
    // Three same-day transactions in any order — net worth is just the anchor.
    let accounts = vec![acct("Checking", dec!(55000))];
    let txs = vec![
        nw_tx("a", "Checking", "2025-01-15", dec!(10000)),
        nw_tx("b", "Checking", "2025-01-15", dec!(-5000)),
        nw_tx("c", "Checking", "2025-01-15", dec!(50000)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(55000)
    );
}

#[test]
fn test_net_worth_excludes_archived() {
    let accounts = vec![
        acct("Checking", dec!(30000)),
        acct("Old Account", dec!(10000)),
    ];
    let txs = vec![
        nw_tx("2", "Checking", "2025-01-15", dec!(0)),
        nw_tx("1", "Old Account", "2025-01-10", dec!(0)),
    ];
    let archived = vec!["Old Account".to_string()];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &archived, "2025-01"),
        dec!(30000)
    );
}

#[test]
fn test_net_worth_account_only_has_future_transactions() {
    // Account B has no transaction on/before January, so it doesn't count then.
    let accounts = vec![
        acct("Account A", dec!(50000)),
        acct("Account B", dec!(-40000)),
    ];
    let txs = vec![
        nw_tx("2", "Account B", "2025-02-10", dec!(-40000)),
        nw_tx("1", "Account A", "2025-01-15", dec!(0)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(50000)
    );
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-02"),
        dec!(10000)
    );
}

#[test]
fn test_net_worth_no_transactions() {
    let accounts = vec![acct("Checking", dec!(30000))];
    assert_eq!(
        calculate_net_worth(&accounts, &[], &[], "2025-01"),
        Decimal::ZERO
    );
}

#[test]
fn test_net_worth_all_accounts_archived() {
    let accounts = vec![acct("Checking", dec!(30000))];
    let txs = vec![nw_tx("1", "Checking", "2025-01-15", dec!(0))];
    let archived = vec!["Checking".to_string()];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &archived, "2025-01"),
        Decimal::ZERO
    );
}

#[test]
fn test_net_worth_negative_balances_credit_cards() {
    let accounts = vec![
        acct("Checking", dec!(50000)),
        acct("Credit Card A", dec!(-15000)),
        acct("Credit Card B", dec!(-3000)),
        acct("Savings", dec!(25000)),
    ];
    let txs = vec![
        nw_tx("4", "Checking", "2025-01-20", dec!(0)),
        nw_tx("3", "Credit Card A", "2025-01-18", dec!(0)),
        nw_tx("2", "Credit Card B", "2025-01-15", dec!(0)),
        nw_tx("1", "Savings", "2025-01-10", dec!(0)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(57000)
    );
}

#[test]
fn test_net_worth_month_boundary_last_day_included() {
    // A January 31 transaction is within January (not "after" the month end).
    let accounts = vec![acct("Checking", dec!(40000))];
    let txs = vec![
        nw_tx("2", "Checking", "2025-01-31", dec!(5000)),
        nw_tx("1", "Checking", "2025-01-01", dec!(0)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(40000)
    );
}

#[test]
fn test_net_worth_first_of_next_month_rolled_back() {
    // A February 1 transaction is after January's end, so it rolls back.
    let accounts = vec![acct("Checking", dec!(38000))];
    let txs = vec![
        nw_tx("2", "Checking", "2025-02-01", dec!(-2000)),
        nw_tx("1", "Checking", "2025-01-15", dec!(0)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(40000)
    );
}

#[test]
fn test_net_worth_far_future_month() {
    // No transactions after the anchor → the anchor stands.
    let accounts = vec![acct("Checking", dec!(30000))];
    let txs = vec![nw_tx("1", "Checking", "2025-01-15", dec!(0))];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2030-12"),
        dec!(30000)
    );
}

#[test]
fn test_net_worth_month_before_any_transactions() {
    let accounts = vec![acct("Checking", dec!(30000))];
    let txs = vec![nw_tx("1", "Checking", "2025-06-15", dec!(0))];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        Decimal::ZERO
    );
}

#[test]
fn test_net_worth_year_boundary() {
    // A -2000 January-2026 transaction means December-2025 ended at 30000.
    let accounts = vec![acct("Checking", dec!(28000))];
    let txs = vec![
        nw_tx("2", "Checking", "2026-01-15", dec!(-2000)),
        nw_tx("1", "Checking", "2025-12-15", dec!(0)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-12"),
        dec!(30000)
    );
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2026-01"),
        dec!(28000)
    );
}

#[test]
fn test_net_worth_handles_timestamp_suffix() {
    // Dates may carry a T00:00:00Z suffix; only the date portion is compared.
    let accounts = vec![acct("Checking", dec!(30000))];
    let txs = vec![
        nw_tx("2", "Checking", "2025-01-15T00:00:00Z", dec!(0)),
        nw_tx("1", "Checking", "2025-01-01T00:00:00Z", dec!(0)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(30000)
    );
}

#[test]
fn test_net_worth_31st_with_timestamp_not_excluded() {
    // "2025-12-31T00:00:00Z" must count as within December, not after it.
    let accounts = vec![acct("Checking", dec!(50000))];
    let txs = vec![
        nw_tx("2", "Checking", "2025-12-31T00:00:00Z", dec!(2000)),
        nw_tx("1", "Checking", "2025-12-15T00:00:00Z", dec!(0)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-12"),
        dec!(50000)
    );
}

#[test]
fn test_net_worth_next_month_excluded_from_current_month() {
    // A +50000 salary on Jan 30 flagged next_month: subtracted from January.
    let accounts = vec![acct("Checking", dec!(60000))];
    let txs = vec![
        nw_tx_nm("2", "Checking", "2025-01-30", dec!(50000)),
        nw_tx("1", "Checking", "2025-01-15", dec!(0)),
    ];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(10000)
    );
}

#[test]
fn test_net_worth_next_month_included_in_receiving_month() {
    // The next_month salary belongs to February's budget, not January's.
    let accounts = vec![acct("Checking", dec!(55000))];
    let txs = vec![
        nw_tx("3", "Checking", "2025-02-15", dec!(-5000)),
        nw_tx_nm("2", "Checking", "2025-01-30", dec!(50000)),
        nw_tx("1", "Checking", "2025-01-15", dec!(0)),
    ];
    // Feb: anchor 55000, no next_month txs in Feb.
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-02"),
        dec!(55000)
    );
    // Jan: 55000 rolled back by Feb's -5000 (= 60000) minus the 50000 salary.
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(10000)
    );
    let change = calculate_net_worth(&accounts, &txs, &[], "2025-02")
        - calculate_net_worth(&accounts, &txs, &[], "2025-01");
    assert_eq!(change, dec!(45000));
}

#[test]
fn test_net_worth_next_month_multiple_transactions() {
    let accounts = vec![acct("Checking", dec!(66185))];
    let txs = vec![
        nw_tx_nm("3", "Checking", "2025-01-30", dec!(5300)),
        nw_tx_nm("2", "Checking", "2025-01-30", dec!(47460)),
        nw_tx_nm("1", "Checking", "2025-01-30", dec!(-1000)),
    ];
    // 66185 - (5300 + 47460 - 1000) = 66185 - 51760 = 14425.
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(14425)
    );
}

#[test]
fn test_net_worth_next_month_only_adjusts_flagged_month() {
    let accounts = vec![acct("Checking", dec!(20000))];
    let txs = vec![
        nw_tx("3", "Checking", "2025-02-10", dec!(10000)),
        nw_tx_nm("2", "Checking", "2025-01-30", dec!(50000)),
        nw_tx("1", "Checking", "2025-01-01", dec!(0)),
    ];
    // February has no next_month txs → just the anchor.
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-02"),
        dec!(20000)
    );
}

#[test]
fn test_net_worth_next_month_with_multiple_accounts() {
    let accounts = vec![acct("Checking", dec!(60000)), acct("Savings", dec!(25000))];
    let txs = vec![
        nw_tx("3", "Savings", "2025-01-15", dec!(0)),
        nw_tx_nm("2", "Checking", "2025-01-30", dec!(50000)),
        nw_tx("1", "Checking", "2025-01-15", dec!(0)),
    ];
    // (60000 + 25000) - 50000 = 35000.
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &[], "2025-01"),
        dec!(35000)
    );
}

#[test]
fn test_net_worth_next_month_on_archived_account_excluded() {
    // The flagged transaction is on an archived account: neither counted nor adjusted.
    let accounts = vec![
        acct("Checking", dec!(10000)),
        acct("Old Account", dec!(60000)),
    ];
    let txs = vec![
        nw_tx_nm("2", "Old Account", "2025-01-30", dec!(50000)),
        nw_tx("1", "Checking", "2025-01-15", dec!(0)),
    ];
    let archived = vec!["Old Account".to_string()];
    assert_eq!(
        calculate_net_worth(&accounts, &txs, &archived, "2025-01"),
        dec!(10000)
    );
}

#[test]
fn test_net_worth_realistic_salary_scenario() {
    // Salary (split across three lines) arrives end of January flagged
    // next_month; February spending brings the balance down. Anchors are the
    // accounts' current (latest) balances.
    let accounts = vec![acct("Checking", dec!(19748)), acct("Budget", dec!(17500))];
    let txs = vec![
        // February
        nw_tx("6", "Checking", "2025-02-24T00:00:00Z", dec!(-41137)),
        nw_tx("5", "Budget", "2025-02-02T00:00:00Z", dec!(750)),
        // January salary (next_month), net +51760 across the three lines
        nw_tx_nm("4", "Checking", "2025-01-30T00:00:00Z", dec!(47460)),
        nw_tx_nm("3", "Checking", "2025-01-30T00:00:00Z", dec!(5300)),
        nw_tx_nm("2", "Checking", "2025-01-30T00:00:00Z", dec!(-1000)),
        nw_tx("1", "Budget", "2025-01-22T00:00:00Z", dec!(0)),
    ];

    // January: Checking rolls back Feb's -41137 → 60885; Budget rolls back
    // Feb's 750 → 16750; minus the 51760 next_month salary.
    let jan_nw = calculate_net_worth(&accounts, &txs, &[], "2025-01");
    assert_eq!(jan_nw, dec!(25875)); // (60885 + 16750) - 51760

    // February: anchors as-is, no next_month txs in February.
    let feb_nw = calculate_net_worth(&accounts, &txs, &[], "2025-02");
    assert_eq!(feb_nw, dec!(37248)); // 19748 + 17500

    assert_eq!(feb_nw - jan_nw, dec!(11373));
}
