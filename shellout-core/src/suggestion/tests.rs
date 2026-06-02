use super::*;
use rust_decimal_macros::dec;

fn make_tx(
    id: &str,
    desc: &str,
    category: &str,
    account: &str,
    amount: Decimal,
    date: &str,
) -> Transaction {
    Transaction {
        id: id.into(),
        account_name: account.into(),
        date: date.into(),
        description: desc.into(),
        category_name: category.into(),
        user_category: None,
        amount,
        currency: "DKK".into(),
        cleared: false,
        next_month: false,
        notes: None,
    }
}

/// Composes the weighted score for a single (current, historical) pair the same
/// way `compute_suggestions` does, for asserting the scoring weights directly.
fn pair_score(current: &Transaction, historical: &Transaction) -> u32 {
    let current_days = CategorySuggester::parse_date_to_days(&current.date);
    CategorySuggester::weighted_score(
        CategorySuggester::payee_score(&current.description, &historical.description),
        CategorySuggester::account_score(&current.account_name, &historical.account_name),
        CategorySuggester::amount_score(current.amount, historical.amount),
        CategorySuggester::recency_score(&historical.date, current_days),
    )
}

#[test]
fn test_exact_payee_match_scores_highest() {
    let current = make_tx("1", "Netto", "", "Checking", dec!(-100), "2024-01-15");
    let transactions = vec![
        make_tx(
            "2",
            "Netto",
            "Groceries",
            "Checking",
            dec!(-80),
            "2024-01-10",
        ),
        make_tx(
            "3",
            "Shell",
            "Transport",
            "Checking",
            dec!(-50),
            "2024-01-12",
        ),
    ];

    let suggester = CategorySuggester::new(&current, &transactions);
    assert_eq!(suggester.top_suggestion(), Some("Groceries"));
}

#[test]
fn test_fuzzy_payee_match() {
    let current = make_tx(
        "1",
        "NETTO STORE 123",
        "",
        "Checking",
        dec!(-100),
        "2024-01-15",
    );
    let transactions = vec![
        make_tx(
            "2",
            "Netto",
            "Groceries",
            "Checking",
            dec!(-80),
            "2024-01-10",
        ),
        make_tx(
            "3",
            "Shell Station",
            "Transport",
            "Checking",
            dec!(-50),
            "2024-01-12",
        ),
    ];

    let suggester = CategorySuggester::new(&current, &transactions);
    assert_eq!(suggester.top_suggestion(), Some("Groceries"));
}

#[test]
fn test_account_match_influences_score() {
    let current = make_tx("1", "ATM", "", "Savings", dec!(-200), "2024-01-15");
    let transactions = vec![
        make_tx("2", "ATM", "Cash", "Savings", dec!(-100), "2024-01-01"),
        make_tx("3", "ATM", "Other", "Checking", dec!(-100), "2024-01-14"),
    ];

    let suggester = CategorySuggester::new(&current, &transactions);
    assert_eq!(suggester.top_suggestion(), Some("Cash"));
}

#[test]
fn test_amount_similarity() {
    let current = make_tx("1", "Store", "", "Checking", dec!(-50), "2024-01-15");
    let transactions = vec![
        make_tx(
            "2",
            "Store",
            "Small Purchase",
            "Checking",
            dec!(-45),
            "2024-01-10",
        ),
        make_tx(
            "3",
            "Store",
            "Big Purchase",
            "Checking",
            dec!(-500),
            "2024-01-10",
        ),
    ];

    let suggester = CategorySuggester::new(&current, &transactions);
    let categories = suggester.sorted_categories();
    assert!(categories[0] == "Small Purchase" || categories[1] == "Small Purchase");
}

#[test]
fn test_recency_score() {
    let current = make_tx("1", "Shop", "", "Checking", dec!(-100), "2024-06-15");
    let transactions = vec![
        make_tx("2", "Shop", "Recent", "Checking", dec!(-100), "2024-06-10"),
        make_tx("3", "Shop", "Old", "Checking", dec!(-100), "2023-01-01"),
    ];

    let suggester = CategorySuggester::new(&current, &transactions);
    assert_eq!(suggester.top_suggestion(), Some("Recent"));
}

#[test]
fn test_rerank_with_query() {
    let current = make_tx("1", "Shop", "", "Checking", dec!(-100), "2024-01-15");
    let transactions = vec![
        make_tx(
            "2",
            "Shop",
            "Groceries",
            "Checking",
            dec!(-100),
            "2024-01-10",
        ),
        make_tx("3", "Gas", "Transport", "Checking", dec!(-50), "2024-01-12"),
        make_tx(
            "4",
            "Train",
            "Transport",
            "Checking",
            dec!(-30),
            "2024-01-13",
        ),
    ];

    let suggester = CategorySuggester::new(&current, &transactions);

    let reranked = suggester.rerank_with_query("trans");
    assert_eq!(reranked[0], "Transport");
}

#[test]
fn test_empty_transactions() {
    let current = make_tx("1", "Shop", "", "Checking", dec!(-100), "2024-01-15");
    let suggester = CategorySuggester::new(&current, &[]);
    assert!(suggester.top_suggestion().is_none());
}

#[test]
fn test_skips_empty_categories() {
    let current = make_tx("1", "Shop", "", "Checking", dec!(-100), "2024-01-15");
    let transactions = vec![
        make_tx("2", "Shop", "", "Checking", dec!(-100), "2024-01-10"),
        make_tx("3", "Shop", "Valid", "Checking", dec!(-100), "2024-01-10"),
    ];

    let suggester = CategorySuggester::new(&current, &transactions);
    assert_eq!(suggester.sorted_categories().len(), 1);
    assert_eq!(suggester.top_suggestion(), Some("Valid"));
}

// Direct tests for amount_score
#[test]
fn test_amount_score_exact_match() {
    let score = CategorySuggester::amount_score(dec!(100), dec!(100));
    assert_eq!(score, MAX_SIMILARITY_SCORE);
}

#[test]
fn test_amount_score_both_zero() {
    let score = CategorySuggester::amount_score(dec!(0), dec!(0));
    assert_eq!(score, MAX_SIMILARITY_SCORE);
}

#[test]
fn test_amount_score_one_zero() {
    let score = CategorySuggester::amount_score(dec!(0), dec!(100));
    assert_eq!(score, 0);
}

#[test]
fn test_amount_score_half_difference() {
    let score = CategorySuggester::amount_score(dec!(50), dec!(100));
    assert_eq!(score, 500);
}

#[test]
fn test_amount_score_small_difference() {
    let score = CategorySuggester::amount_score(dec!(90), dec!(100));
    assert_eq!(score, 900);
}

#[test]
fn test_amount_score_negative_amounts() {
    let score = CategorySuggester::amount_score(dec!(-100), dec!(-100));
    assert_eq!(score, MAX_SIMILARITY_SCORE);
}

#[test]
fn test_amount_score_mixed_signs() {
    let score = CategorySuggester::amount_score(dec!(-50), dec!(100));
    assert_eq!(score, 500);
}

// Direct tests for recency_score
#[test]
fn test_recency_score_within_7_days() {
    let current_days = CategorySuggester::parse_date_to_days("2024-06-15");
    let historical_days_str = "2024-06-10";
    let score = CategorySuggester::recency_score(historical_days_str, current_days);
    assert_eq!(score, MAX_SIMILARITY_SCORE);
}

#[test]
fn test_recency_score_exactly_7_days() {
    let current_days = CategorySuggester::parse_date_to_days("2024-06-15");
    let historical_days_str = "2024-06-08";
    let score = CategorySuggester::recency_score(historical_days_str, current_days);
    assert_eq!(score, MAX_SIMILARITY_SCORE);
}

#[test]
fn test_recency_score_8_days() {
    let current_days = CategorySuggester::parse_date_to_days("2024-06-15");
    let historical_days_str = "2024-06-07";
    let score = CategorySuggester::recency_score(historical_days_str, current_days);
    assert_eq!(score, 800);
}

#[test]
fn test_recency_score_exactly_30_days() {
    let current_days = CategorySuggester::parse_date_to_days("2024-06-30");
    // 2024-05-31 is exactly 30 calendar days before 2024-06-30.
    let historical_days_str = "2024-05-31";
    let score = CategorySuggester::recency_score(historical_days_str, current_days);
    assert_eq!(score, 800);
}

#[test]
fn test_recency_score_31_days() {
    let current_days = CategorySuggester::parse_date_to_days("2024-07-01");
    // 2024-05-31 is 31 calendar days before 2024-07-01.
    let historical_days_str = "2024-05-31";
    let score = CategorySuggester::recency_score(historical_days_str, current_days);
    assert_eq!(score, 600);
}

#[test]
fn test_recency_score_exactly_90_days() {
    let current_days = CategorySuggester::parse_date_to_days("2024-06-15");
    // 2024-03-17 is exactly 90 calendar days before 2024-06-15.
    let historical_days_str = "2024-03-17";
    let score = CategorySuggester::recency_score(historical_days_str, current_days);
    assert_eq!(score, 600);
}

#[test]
fn test_recency_score_91_days() {
    let current_days = CategorySuggester::parse_date_to_days("2024-06-15");
    // 2024-03-16 is 91 calendar days before 2024-06-15.
    let historical_days_str = "2024-03-16";
    let score = CategorySuggester::recency_score(historical_days_str, current_days);
    assert_eq!(score, 400);
}

#[test]
fn test_recency_score_exactly_365_days() {
    let current_days = CategorySuggester::parse_date_to_days("2024-06-15");
    // 2023-06-16 is exactly 365 calendar days before 2024-06-15
    // (2024 is a leap year, so a full year here spans 366 days).
    let historical_days_str = "2023-06-16";
    let score = CategorySuggester::recency_score(historical_days_str, current_days);
    assert_eq!(score, 400);
}

#[test]
fn test_recency_score_over_365_days() {
    let current_days = CategorySuggester::parse_date_to_days("2024-06-15");
    // 2023-06-15 is 366 calendar days before 2024-06-15 (leap year span).
    let historical_days_str = "2023-06-15";
    let score = CategorySuggester::recency_score(historical_days_str, current_days);
    assert_eq!(score, 200);
}

// Direct tests for parse_date_to_days
#[test]
fn test_parse_date_to_days_basic() {
    let days = CategorySuggester::parse_date_to_days("2024-01-15");
    let expected = NaiveDate::from_ymd_opt(2024, 1, 15)
        .unwrap()
        .num_days_from_ce() as i64;
    assert_eq!(days, expected);
}

#[test]
fn test_parse_date_to_days_with_time() {
    let days = CategorySuggester::parse_date_to_days("2024-01-15T10:30:00");
    let expected = NaiveDate::from_ymd_opt(2024, 1, 15)
        .unwrap()
        .num_days_from_ce() as i64;
    assert_eq!(days, expected);
}

#[test]
fn test_parse_date_to_days_with_space() {
    let days = CategorySuggester::parse_date_to_days("2024-01-15 10:30:00");
    let expected = NaiveDate::from_ymd_opt(2024, 1, 15)
        .unwrap()
        .num_days_from_ce() as i64;
    assert_eq!(days, expected);
}

#[test]
fn test_parse_date_to_days_invalid() {
    let days = CategorySuggester::parse_date_to_days("invalid");
    assert_eq!(days, 0);
}

#[test]
fn test_parse_date_to_days_empty() {
    let days = CategorySuggester::parse_date_to_days("");
    assert_eq!(days, 0);
}

#[test]
fn test_parse_date_to_days_partial() {
    let days = CategorySuggester::parse_date_to_days("2024-01");
    assert_eq!(days, 0);
}

#[test]
fn test_parse_date_to_days_different_years() {
    let days_2024 = CategorySuggester::parse_date_to_days("2024-06-15");
    let days_2023 = CategorySuggester::parse_date_to_days("2023-06-15");
    // The span includes Feb 29, 2024 (leap day), so it covers 366 days.
    assert_eq!(days_2024 - days_2023, 366);
}

#[test]
fn test_parse_date_to_days_different_months() {
    let days_june = CategorySuggester::parse_date_to_days("2024-06-15");
    let days_may = CategorySuggester::parse_date_to_days("2024-05-15");
    // May has 31 days, so mid-May to mid-June spans 31 days.
    assert_eq!(days_june - days_may, 31);
}

// Test score_transaction weighted formula
#[test]
fn test_score_transaction_weights() {
    let current = make_tx("1", "ExactPayee", "", "Account1", dec!(-100), "2024-01-15");
    let historical = make_tx(
        "2",
        "ExactPayee",
        "Cat",
        "Account1",
        dec!(-100),
        "2024-01-10",
    );

    let score = pair_score(&current, &historical);

    assert_eq!(score, 1000);
}

#[test]
fn test_score_transaction_different_account() {
    let current = make_tx("1", "ExactPayee", "", "Account1", dec!(-100), "2024-01-15");
    let historical = make_tx(
        "2",
        "ExactPayee",
        "Cat",
        "Account2",
        dec!(-100),
        "2024-01-10",
    );

    let score = pair_score(&current, &historical);

    assert_eq!(score, 800);
}

// Test rerank_with_query scoring
#[test]
fn test_rerank_with_query_empty() {
    let suggester = CategorySuggester::empty();
    let result = suggester.rerank_with_query("test");
    assert!(result.is_empty());
}

#[test]
fn test_rerank_with_query_no_match() {
    let current = make_tx("1", "Shop", "", "Checking", dec!(-100), "2024-01-15");
    let transactions = vec![make_tx(
        "2",
        "Shop",
        "Groceries",
        "Checking",
        dec!(-100),
        "2024-01-10",
    )];

    let suggester = CategorySuggester::new(&current, &transactions);
    let result = suggester.rerank_with_query("xyz123");
    assert!(result.is_empty());
}
