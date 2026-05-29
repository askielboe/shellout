//! Category suggestion scoring for transaction categorization.
//!
//! Given a transaction, ranks categories from historical data using
//! payee similarity, account match, amount proximity, and recency.

use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use std::collections::HashMap;

use crate::matching::{MAX_SIMILARITY_SCORE, fuzzy_score, payee_similarity};
use crate::models::Transaction;

const WEIGHT_PAYEE: f64 = 0.60;
const WEIGHT_ACCOUNT: f64 = 0.20;
const WEIGHT_AMOUNT: f64 = 0.10;
const WEIGHT_RECENCY: f64 = 0.10;

struct CategorySuggestion {
    category: String,
    score: u32,
}

/// Suggests categories for a transaction based on historical data.
///
/// Scores are computed using payee similarity, account match,
/// amount proximity, and recency.
pub struct CategorySuggester {
    suggestions: Vec<CategorySuggestion>,
}

impl CategorySuggester {
    /// Creates a new suggester by scoring `all_transactions` against `current`.
    pub fn new(current: &Transaction, all_transactions: &[Transaction]) -> Self {
        let suggestions = Self::compute_suggestions(current, all_transactions);
        Self { suggestions }
    }

    /// Creates a suggester with no suggestions.
    pub fn empty() -> Self {
        Self {
            suggestions: vec![],
        }
    }

    fn compute_suggestions(
        current: &Transaction,
        all_transactions: &[Transaction],
    ) -> Vec<CategorySuggestion> {
        let mut category_scores: HashMap<String, u32> = HashMap::new();

        let now_days = Self::parse_date_to_days(&current.date);

        for tx in all_transactions {
            let category = tx.display_category();
            if category.is_empty() {
                continue;
            }

            let score = Self::score_transaction(current, tx, now_days);

            category_scores
                .entry(category.to_string())
                .and_modify(|best| {
                    if score > *best {
                        *best = score;
                    }
                })
                .or_insert(score);
        }

        let mut suggestions: Vec<_> = category_scores
            .into_iter()
            .map(|(category, score)| CategorySuggestion { category, score })
            .collect();

        suggestions.sort_by(|a, b| b.score.cmp(&a.score));
        suggestions
    }

    fn score_transaction(
        current: &Transaction,
        historical: &Transaction,
        current_days: i64,
    ) -> u32 {
        let payee_score = Self::payee_score(&current.description, &historical.description);
        let account_score = Self::account_score(&current.account_name, &historical.account_name);
        let amount_score = Self::amount_score(current.amount, historical.amount);
        let recency_score = Self::recency_score(&historical.date, current_days);

        let weighted = (payee_score as f64 * WEIGHT_PAYEE)
            + (account_score as f64 * WEIGHT_ACCOUNT)
            + (amount_score as f64 * WEIGHT_AMOUNT)
            + (recency_score as f64 * WEIGHT_RECENCY);

        weighted as u32
    }

    fn payee_score(current: &str, historical: &str) -> u32 {
        payee_similarity(current, historical)
    }

    fn account_score(current: &str, historical: &str) -> u32 {
        if current == historical {
            MAX_SIMILARITY_SCORE
        } else {
            0
        }
    }

    fn amount_score(current: Decimal, historical: Decimal) -> u32 {
        let c = current.abs();
        let h = historical.abs();

        if c.is_zero() && h.is_zero() {
            return MAX_SIMILARITY_SCORE;
        }

        let max_val = c.max(h);
        if max_val.is_zero() {
            return MAX_SIMILARITY_SCORE;
        }

        let diff = (c - h).abs();
        let ratio = diff / max_val;

        let ratio_f64: f64 = ratio.try_into().unwrap_or(1.0);
        let score = (1.0 - ratio_f64.min(1.0)) * MAX_SIMILARITY_SCORE as f64;
        score as u32
    }

    fn recency_score(historical_date: &str, current_days: i64) -> u32 {
        let historical_days = Self::parse_date_to_days(historical_date);
        let days_diff = (current_days - historical_days).abs();

        if days_diff <= 7 {
            MAX_SIMILARITY_SCORE
        } else if days_diff <= 30 {
            800
        } else if days_diff <= 90 {
            600
        } else if days_diff <= 365 {
            400
        } else {
            200
        }
    }

    /// Converts a `YYYY-MM-DD` date (optionally with a time suffix) into a
    /// count of days, used only to compare recency between transactions.
    ///
    /// Returns 0 for dates that are malformed or fail calendar validation,
    /// which pushes them into the lowest recency bucket. Uses real calendar
    /// math so month lengths and leap years are counted accurately.
    fn parse_date_to_days(date: &str) -> i64 {
        let parts: Vec<&str> = date.split(&['-', 'T', ' '][..]).collect();
        if parts.len() < 3 {
            return 0;
        }
        let (Ok(year), Ok(month), Ok(day)) = (
            parts[0].parse::<i32>(),
            parts[1].parse::<u32>(),
            parts[2].parse::<u32>(),
        ) else {
            return 0;
        };
        match NaiveDate::from_ymd_opt(year, month, day) {
            Some(date) => date.num_days_from_ce() as i64,
            None => 0,
        }
    }

    /// Returns the highest-scoring category, if any.
    pub fn top_suggestion(&self) -> Option<&str> {
        self.suggestions.first().map(|s| s.category.as_str())
    }

    /// Returns all suggested categories sorted by score (descending).
    pub fn sorted_categories(&self) -> Vec<String> {
        self.suggestions
            .iter()
            .map(|s| s.category.clone())
            .collect()
    }

    /// Re-ranks suggestions using a fuzzy search query.
    ///
    /// The query match score is weighted 3x relative to the base suggestion
    /// score, so typing a search term strongly influences the ranking.
    pub fn rerank_with_query(&self, query: &str) -> Vec<String> {
        if query.is_empty() {
            return self.sorted_categories();
        }

        let mut scored: Vec<_> = self
            .suggestions
            .iter()
            .filter_map(|s| {
                fuzzy_score(query, &s.category).map(|query_score| {
                    let combined = (query_score as u64 * 3) + (s.score as u64);
                    (s.category.clone(), combined)
                })
            })
            .collect();

        scored.sort_by(|a, b| b.1.cmp(&a.1));
        scored.into_iter().map(|(cat, _)| cat).collect()
    }
}

#[cfg(test)]
mod tests {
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
            balance: dec!(0),
            currency: "DKK".into(),
            cleared: false,
            next_month: false,
            notes: None,
        }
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

        let current_days = CategorySuggester::parse_date_to_days(&current.date);
        let score = CategorySuggester::score_transaction(&current, &historical, current_days);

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

        let current_days = CategorySuggester::parse_date_to_days(&current.date);
        let score = CategorySuggester::score_transaction(&current, &historical, current_days);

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
}
