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
        payee_similarity(&current.description, &historical.description),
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

#[test]
fn amount_score_cases() {
    for (current, historical, expected) in [
        (dec!(100), dec!(100), 1000),
        (dec!(0), dec!(0), 1000),
        (dec!(0), dec!(100), 0),
        (dec!(50), dec!(100), 500),
        (dec!(90), dec!(100), 900),
        (dec!(-100), dec!(-100), 1000),
        (dec!(-50), dec!(100), 500),
    ] {
        assert_eq!(
            CategorySuggester::amount_score(current, historical),
            expected
        );
    }
}

#[test]
fn recency_score_cases() {
    for (current, historical, expected) in [
        ("2024-06-15", "2024-06-10", 1000),
        ("2024-06-15", "2024-06-08", 1000),
        ("2024-06-15", "2024-06-07", 800),
        ("2024-06-30", "2024-05-31", 800),
        ("2024-07-01", "2024-05-31", 600),
        ("2024-06-15", "2024-03-17", 600),
        ("2024-06-15", "2024-03-16", 400),
        ("2024-06-15", "2023-06-16", 400),
        ("2024-06-15", "2023-06-15", 200),
    ] {
        let current_days = CategorySuggester::parse_date_to_days(current);
        assert_eq!(
            CategorySuggester::recency_score(historical, current_days),
            expected
        );
    }
}

#[test]
fn parse_date_to_days_cases() {
    let expected = NaiveDate::from_ymd_opt(2024, 1, 15)
        .unwrap()
        .num_days_from_ce() as i64;
    for date in [
        "2024-01-15",
        "2024-1-15",
        "2024-01-15T10:30:00",
        "2024-01-15 10:30:00",
        "2024-01-15-extra",
    ] {
        assert_eq!(
            CategorySuggester::parse_date_to_days(date),
            expected,
            "{date}"
        );
    }
    for date in ["invalid", "", "2024-01", "2024-01-15suffix", "2024-02-30"] {
        assert_eq!(CategorySuggester::parse_date_to_days(date), 0, "{date}");
    }

    assert_eq!(
        CategorySuggester::parse_date_to_days("2024-06-15")
            - CategorySuggester::parse_date_to_days("2023-06-15"),
        366
    );
    assert_eq!(
        CategorySuggester::parse_date_to_days("2024-06-15")
            - CategorySuggester::parse_date_to_days("2024-05-15"),
        31
    );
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
