#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rust_decimal::Decimal;

    use crate::components::budget::calculations::{extract_month, months_between, parse_month};
    use crate::components::budget::{CategorySum, aggregate_category_sums};
    use crate::picker::{fuzzy_score, payee_similarity};

    fn arb_decimal() -> impl Strategy<Value = Decimal> {
        (-1_000_000i64..1_000_000i64).prop_map(|v| Decimal::new(v, 2))
    }

    fn arb_optional_decimal() -> impl Strategy<Value = Option<Decimal>> {
        prop_oneof![Just(None), arb_decimal().prop_map(Some)]
    }

    fn arb_category_sum() -> impl Strategy<Value = CategorySum> {
        (
            "[a-zA-Z ]{1,20}",
            arb_decimal(),
            arb_decimal(),
            arb_decimal(),
            arb_optional_decimal(),
            arb_optional_decimal(),
            arb_decimal().prop_map(|d| d.abs()),
            arb_decimal().prop_map(|d| d.abs()),
            arb_decimal().prop_map(|d| d.abs()),
            arb_decimal().prop_map(|d| d.abs()),
            any::<bool>(),
        )
            .prop_map(
                |(
                    category,
                    rollover,
                    inflow,
                    outflow,
                    budget,
                    avg_12m_spending,
                    scheduled_due,
                    scheduled_savings_needed,
                    scheduled_savings_accumulated,
                    target_needed,
                    all_cleared,
                )| {
                    CategorySum {
                        category,
                        rollover,
                        inflow,
                        outflow,
                        budget,
                        avg_12m_spending,
                        scheduled_due,
                        scheduled_savings_needed,
                        scheduled_savings_accumulated,
                        target_needed,
                        all_cleared,
                    }
                },
            )
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        #[test]
        fn prop_category_sum_net_equals_inflow_minus_outflow(
            inflow in arb_decimal(),
            outflow in arb_decimal(),
        ) {
            let cs = CategorySum {
                category: "Test".to_string(),
                rollover: Decimal::ZERO,
                inflow,
                outflow,
                budget: None,
                avg_12m_spending: None,
                scheduled_due: Decimal::ZERO,
                scheduled_savings_needed: Decimal::ZERO,
                scheduled_savings_accumulated: Decimal::ZERO,
                target_needed: Decimal::ZERO,
                all_cleared: false,
            };
            prop_assert_eq!(cs.net(), inflow - outflow);
        }

        #[test]
        fn prop_category_sum_balance_formula(
            rollover in arb_decimal(),
            inflow in arb_decimal(),
            outflow in arb_decimal(),
            budget in arb_optional_decimal(),
        ) {
            let cs = CategorySum {
                category: "Test".to_string(),
                rollover,
                inflow,
                outflow,
                budget,
                avg_12m_spending: None,
                scheduled_due: Decimal::ZERO,
                scheduled_savings_needed: Decimal::ZERO,
                scheduled_savings_accumulated: Decimal::ZERO,
                target_needed: Decimal::ZERO,
                all_cleared: false,
            };
            let expected = rollover + (inflow - outflow) + budget.unwrap_or(Decimal::ZERO);
            prop_assert_eq!(cs.balance(), expected);
        }

        #[test]
        fn prop_category_sum_obligations_formula(
            scheduled_due in arb_decimal().prop_map(|d| d.abs()),
            scheduled_savings_needed in arb_decimal().prop_map(|d| d.abs()),
            scheduled_savings_accumulated in arb_decimal().prop_map(|d| d.abs()),
            target_needed in arb_decimal().prop_map(|d| d.abs()),
        ) {
            let cs = CategorySum {
                category: "Test".to_string(),
                rollover: Decimal::ZERO,
                inflow: Decimal::ZERO,
                outflow: Decimal::ZERO,
                budget: None,
                avg_12m_spending: None,
                scheduled_due,
                scheduled_savings_needed,
                scheduled_savings_accumulated,
                target_needed,
                all_cleared: false,
            };
            let expected = scheduled_due + scheduled_savings_needed + scheduled_savings_accumulated + target_needed;
            prop_assert_eq!(cs.obligations(), expected);
        }

        #[test]
        fn prop_category_sum_available_never_exceeds_balance(cs in arb_category_sum()) {
            let available = cs.available();
            let balance = cs.balance();
            if balance >= Decimal::ZERO {
                prop_assert!(available <= balance, "available {} > balance {}", available, balance);
            }
        }

        #[test]
        fn prop_category_sum_needed_non_negative(cs in arb_category_sum()) {
            prop_assert!(cs.needed() >= Decimal::ZERO);
        }

        #[test]
        fn prop_aggregate_sums_rollover(sums in prop::collection::vec(arb_category_sum(), 0..10)) {
            let refs: Vec<&CategorySum> = sums.iter().collect();
            let agg = aggregate_category_sums(&refs);
            let expected: Decimal = sums.iter().map(|s| s.rollover).sum();
            prop_assert_eq!(agg.rollover, expected);
        }

        #[test]
        fn prop_aggregate_sums_inflow(sums in prop::collection::vec(arb_category_sum(), 0..10)) {
            let refs: Vec<&CategorySum> = sums.iter().collect();
            let agg = aggregate_category_sums(&refs);
            let expected: Decimal = sums.iter().map(|s| s.inflow).sum();
            prop_assert_eq!(agg.inflow, expected);
        }

        #[test]
        fn prop_aggregate_sums_outflow(sums in prop::collection::vec(arb_category_sum(), 0..10)) {
            let refs: Vec<&CategorySum> = sums.iter().collect();
            let agg = aggregate_category_sums(&refs);
            let expected: Decimal = sums.iter().map(|s| s.outflow).sum();
            prop_assert_eq!(agg.outflow, expected);
        }

        #[test]
        fn prop_aggregate_budget_sum_when_all_have_budgets(
            budgets in prop::collection::vec(arb_decimal(), 1..10)
        ) {
            let sums: Vec<CategorySum> = budgets
                .iter()
                .map(|b| CategorySum {
                    category: "Test".to_string(),
                    rollover: Decimal::ZERO,
                    inflow: Decimal::ZERO,
                    outflow: Decimal::ZERO,
                    budget: Some(*b),
                    avg_12m_spending: None,
                    scheduled_due: Decimal::ZERO,
                    scheduled_savings_needed: Decimal::ZERO,
                    scheduled_savings_accumulated: Decimal::ZERO,
                    target_needed: Decimal::ZERO,
                    all_cleared: false,
                })
                .collect();
            let refs: Vec<&CategorySum> = sums.iter().collect();
            let agg = aggregate_category_sums(&refs);
            let expected: Decimal = budgets.iter().copied().sum();
            prop_assert_eq!(agg.budget, Some(expected));
        }

        #[test]
        fn prop_aggregate_budget_none_when_no_budgets(
            count in 1usize..10
        ) {
            let sums: Vec<CategorySum> = (0..count)
                .map(|_| CategorySum {
                    category: "Test".to_string(),
                    rollover: Decimal::ZERO,
                    inflow: Decimal::ZERO,
                    outflow: Decimal::ZERO,
                    budget: None,
                    avg_12m_spending: None,
                    scheduled_due: Decimal::ZERO,
                    scheduled_savings_needed: Decimal::ZERO,
                    scheduled_savings_accumulated: Decimal::ZERO,
                    target_needed: Decimal::ZERO,
                    all_cleared: false,
                })
                .collect();
            let refs: Vec<&CategorySum> = sums.iter().collect();
            let agg = aggregate_category_sums(&refs);
            prop_assert_eq!(agg.budget, None);
        }

        #[test]
        fn prop_aggregate_all_cleared_and(sums in prop::collection::vec(arb_category_sum(), 1..10)) {
            let refs: Vec<&CategorySum> = sums.iter().collect();
            let agg = aggregate_category_sums(&refs);
            let expected = sums.iter().all(|s| s.all_cleared);
            prop_assert_eq!(agg.all_cleared, expected);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        #[test]
        fn prop_extract_month_returns_valid_or_empty(date in ".*") {
            let result = extract_month(&date);
            prop_assert!(
                result.is_empty() || result.len() == 7,
                "extract_month returned '{}' which is neither empty nor 7 chars",
                result
            );
        }

        #[test]
        fn prop_extract_month_from_valid_date(
            year in 1900u32..2100,
            month in 1u32..=12,
            day in 1u32..=28
        ) {
            let date = format!("{:04}-{:02}-{:02}", year, month, day);
            let result = extract_month(&date);
            prop_assert_eq!(result, format!("{:04}-{:02}", year, month));
        }

        #[test]
        fn prop_parse_month_valid_format(year in 1900i32..2100, month in 1u32..=12) {
            let m = format!("{:04}-{:02}", year, month);
            let result = parse_month(&m);
            prop_assert_eq!(result, Some((year, month)));
        }

        #[test]
        fn prop_parse_month_invalid_returns_none(s in "[^0-9-]+") {
            let result = parse_month(&s);
            prop_assert!(result.is_none());
        }

        #[test]
        fn prop_months_between_self_is_zero(year in 1900i32..2100, month in 1u32..=12) {
            let m = format!("{:04}-{:02}", year, month);
            prop_assert_eq!(months_between(&m, &m), 0);
        }

        #[test]
        fn prop_months_between_antisymmetric(
            year1 in 1900i32..2100,
            month1 in 1u32..=12,
            year2 in 1900i32..2100,
            month2 in 1u32..=12,
        ) {
            let m1 = format!("{:04}-{:02}", year1, month1);
            let m2 = format!("{:04}-{:02}", year2, month2);
            let forward = months_between(&m1, &m2);
            let backward = months_between(&m2, &m1);
            prop_assert_eq!(forward, -backward);
        }

        #[test]
        fn prop_months_between_year_difference(
            base_year in 1900i32..2090,
            month in 1u32..=12,
            year_diff in 1i32..10,
        ) {
            let m1 = format!("{:04}-{:02}", base_year, month);
            let m2 = format!("{:04}-{:02}", base_year + year_diff, month);
            let result = months_between(&m1, &m2);
            prop_assert_eq!(result, year_diff * 12);
        }

        #[test]
        fn prop_months_between_month_difference(
            year in 1900i32..2100,
            month1 in 1u32..=12,
            month2 in 1u32..=12,
        ) {
            let m1 = format!("{:04}-{:02}", year, month1);
            let m2 = format!("{:04}-{:02}", year, month2);
            let result = months_between(&m1, &m2);
            prop_assert_eq!(result, month2 as i32 - month1 as i32);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        #[test]
        fn prop_fuzzy_score_empty_query_matches(target in "\\PC*") {
            let result = fuzzy_score("", &target);
            prop_assert!(result.is_some());
        }

        #[test]
        fn prop_fuzzy_score_exact_match_scores_high(query in "[a-zA-Z]{1,10}") {
            let score = fuzzy_score(&query, &query);
            prop_assert!(score.is_some());
            prop_assert!(score.unwrap() > 0);
        }

        #[test]
        fn prop_fuzzy_score_handles_unicode(
            query in "[a-zA-ZæøåÆØÅéèêëüöä]{0,10}",
            target in "[a-zA-ZæøåÆØÅéèêëüöä ]{0,50}",
        ) {
            let _ = fuzzy_score(&query, &target);
        }

        #[test]
        fn prop_fuzzy_score_handles_emoji(
            base in "[a-zA-Z]{0,5}",
            target in "[a-zA-Z ]{0,20}",
        ) {
            let query_with_emoji = format!("{}🎉", base);
            let target_with_emoji = format!("{}🎉{}", target, base);
            let _ = fuzzy_score(&query_with_emoji, &target_with_emoji);
        }

        #[test]
        fn prop_payee_similarity_symmetric(
            payee1 in "[a-zA-ZæøåÆØÅ ]{1,30}",
            payee2 in "[a-zA-ZæøåÆØÅ ]{1,30}",
        ) {
            let score1 = payee_similarity(&payee1, &payee2);
            let score2 = payee_similarity(&payee2, &payee1);
            prop_assert_eq!(score1, score2);
        }

        #[test]
        fn prop_payee_similarity_case_insensitive(payee in "[a-zA-Z]{1,20}") {
            let upper = payee.to_uppercase();
            let lower = payee.to_lowercase();
            let score = payee_similarity(&upper, &lower);
            prop_assert_eq!(score, 1000, "Case-insensitive match should score 1000");
        }

        #[test]
        fn prop_payee_similarity_empty_returns_zero(payee in "[a-zA-Z]{1,20}") {
            prop_assert_eq!(payee_similarity("", &payee), 0);
            prop_assert_eq!(payee_similarity(&payee, ""), 0);
        }

        #[test]
        fn prop_payee_similarity_max_score(payee in "[a-zA-Z]{1,20}") {
            let score = payee_similarity(&payee, &payee);
            prop_assert_eq!(score, 1000);
        }

        #[test]
        fn prop_payee_similarity_bounded(
            payee1 in "[a-zA-ZæøåÆØÅ ]{1,30}",
            payee2 in "[a-zA-ZæøåÆØÅ ]{1,30}",
        ) {
            let score = payee_similarity(&payee1, &payee2);
            prop_assert!(score <= 1000, "Score {} exceeds max 1000", score);
        }
    }
}
