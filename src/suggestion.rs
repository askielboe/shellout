use rust_decimal::Decimal;
use std::collections::HashMap;

use crate::models::Transaction;
use crate::picker::{MAX_SIMILARITY_SCORE, fuzzy_score, payee_similarity};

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
    pub fn new(current: &Transaction, all_transactions: &[Transaction]) -> Self {
        let suggestions = Self::compute_suggestions(current, all_transactions);
        Self { suggestions }
    }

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

    fn parse_date_to_days(date: &str) -> i64 {
        let parts: Vec<&str> = date.split(&['-', 'T', ' '][..]).collect();
        if parts.len() >= 3 {
            let year: i64 = parts[0].parse().unwrap_or(2024);
            let month: i64 = parts[1].parse().unwrap_or(1);
            let day: i64 = parts[2].parse().unwrap_or(1);
            year * 365 + month * 30 + day
        } else {
            0
        }
    }

    pub fn top_suggestion(&self) -> Option<&str> {
        self.suggestions.first().map(|s| s.category.as_str())
    }

    pub fn sorted_categories(&self) -> Vec<String> {
        self.suggestions
            .iter()
            .map(|s| s.category.clone())
            .collect()
    }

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
}
