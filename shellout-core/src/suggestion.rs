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

        // The current transaction is fixed across the loop, so payee similarity
        // and account match depend only on the historical value. Memoize them by
        // that value to collapse the (expensive, fuzzy) payee comparison to one
        // computation per distinct payee instead of one per transaction — the
        // dominant cost when scoring a large history.
        let mut payee_memo: HashMap<&str, u32> = HashMap::new();
        let mut account_memo: HashMap<&str, u32> = HashMap::new();
        let mut amount_memo: HashMap<Decimal, u32> = HashMap::new();
        let mut recency_memo: HashMap<&str, u32> = HashMap::new();

        for tx in all_transactions {
            let category = tx.display_category();
            if category.is_empty() {
                continue;
            }

            let payee_score = *payee_memo
                .entry(tx.description.as_str())
                .or_insert_with(|| Self::payee_score(&current.description, &tx.description));
            let account_score = *account_memo
                .entry(tx.account_name.as_str())
                .or_insert_with(|| Self::account_score(&current.account_name, &tx.account_name));
            let amount_score = *amount_memo
                .entry(tx.amount)
                .or_insert_with(|| Self::amount_score(current.amount, tx.amount));
            let recency_score = *recency_memo
                .entry(tx.date.as_str())
                .or_insert_with(|| Self::recency_score(&tx.date, now_days));
            let score =
                Self::weighted_score(payee_score, account_score, amount_score, recency_score);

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

        suggestions.sort_by_key(|s| std::cmp::Reverse(s.score));
        suggestions
    }

    fn weighted_score(
        payee_score: u32,
        account_score: u32,
        amount_score: u32,
        recency_score: u32,
    ) -> u32 {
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

        scored.sort_by_key(|s| std::cmp::Reverse(s.1));
        scored.into_iter().map(|(cat, _)| cat).collect()
    }
}

#[cfg(test)]
mod tests;
