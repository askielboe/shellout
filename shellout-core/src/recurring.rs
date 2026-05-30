//! Recurring transaction detection and pattern matching.
//!
//! Analyzes transaction history to find recurring payment patterns
//! (weekly, monthly, quarterly, yearly) and generates schedule suggestions.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use rust_decimal::prelude::*;

use crate::matching::payee_similarity;
use crate::models::{Recurrence, ScheduledTransaction, Transaction};

const PAYEE_SIMILARITY_THRESHOLD: u32 = 800;

/// A detected recurring transaction pattern that can become a schedule.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RecurringSuggestion {
    pub id: String,
    pub description: String,
    pub category: String,
    pub mean_amount: Decimal,
    pub amount_variance_pct: f64,
    pub recurrence: Recurrence,
    pub next_date: String,
    pub confidence: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum IntervalPattern {
    Weekly,
    Biweekly,
    Monthly,
    Quarterly,
    Yearly,
}

impl IntervalPattern {
    fn target_days(&self) -> f64 {
        match self {
            IntervalPattern::Weekly => 7.0,
            IntervalPattern::Biweekly => 14.0,
            IntervalPattern::Monthly => 30.0,
            IntervalPattern::Quarterly => 91.0,
            IntervalPattern::Yearly => 365.0,
        }
    }

    fn tolerance(&self) -> f64 {
        match self {
            IntervalPattern::Weekly => 2.0,
            IntervalPattern::Biweekly => 3.0,
            IntervalPattern::Monthly => 5.0,
            IntervalPattern::Quarterly => 10.0,
            IntervalPattern::Yearly => 15.0,
        }
    }

    fn to_recurrence(self, day_of_month: Option<u8>) -> Recurrence {
        match self {
            IntervalPattern::Weekly => Recurrence::Weekly,
            IntervalPattern::Biweekly => Recurrence::Biweekly,
            IntervalPattern::Monthly => {
                if let Some(day) = day_of_month {
                    Recurrence::Monthly(day.min(28))
                } else {
                    Recurrence::Monthly(15)
                }
            }
            IntervalPattern::Quarterly => Recurrence::Quarterly,
            IntervalPattern::Yearly => Recurrence::Yearly,
        }
    }

    fn display(&self) -> &'static str {
        match self {
            IntervalPattern::Weekly => "Weekly",
            IntervalPattern::Biweekly => "Bi-weekly",
            IntervalPattern::Monthly => "Monthly",
            IntervalPattern::Quarterly => "Quarterly",
            IntervalPattern::Yearly => "Yearly",
        }
    }
}

/// Analyzes transaction history to detect recurring payment patterns.
///
/// Groups similar payees and identifies weekly, monthly, quarterly,
/// or yearly patterns based on date intervals and amount consistency.
pub struct RecurringDetector<'a> {
    transactions: &'a [Transaction],
    matched_transaction_ids: HashSet<String>,
    existing_schedules: &'a [ScheduledTransaction],
    ignored_suggestion_ids: HashSet<String>,
    cutoff_date: NaiveDate,
    today: NaiveDate,
}

impl<'a> RecurringDetector<'a> {
    /// Creates a new detector analyzing the given transactions.
    ///
    /// Transactions in `matched_transaction_ids` are excluded from analysis.
    /// Suggestions matching `existing_schedules` are filtered out.
    /// Suggestions with IDs in `ignored_suggestion_ids` are returned separately.
    pub fn new(
        transactions: &'a [Transaction],
        matched_transaction_ids: HashSet<String>,
        existing_schedules: &'a [ScheduledTransaction],
        ignored_suggestion_ids: HashSet<String>,
    ) -> Self {
        let today = chrono::Local::now().date_naive();
        Self {
            transactions,
            matched_transaction_ids,
            existing_schedules,
            ignored_suggestion_ids,
            cutoff_date: today - chrono::Duration::days(365),
            today,
        }
    }

    /// Overrides the reference date used for the 12-month recency cutoff and
    /// recency confidence scoring.
    ///
    /// Production uses the current date via [`RecurringDetector::new`]; this
    /// builder lets tests pin a deterministic "today" so detection results do
    /// not change as wall-clock time advances.
    pub fn with_reference_date(mut self, today: NaiveDate) -> Self {
        self.today = today;
        self.cutoff_date = today - chrono::Duration::days(365);
        self
    }

    /// Detects recurring patterns and returns (active suggestions, ignored suggestions).
    pub fn detect(&self) -> (Vec<RecurringSuggestion>, Vec<RecurringSuggestion>) {
        let groups = self.group_by_payee();
        let mut suggestions = Vec::new();
        let mut ignored = Vec::new();

        for (_, txns) in groups {
            if txns.len() < 3 {
                continue;
            }

            if let Some(suggestion) = self.analyze_group(&txns) {
                if self.matches_existing_schedule(&suggestion.description) {
                    continue;
                }
                if self.ignored_suggestion_ids.contains(&suggestion.id) {
                    ignored.push(suggestion);
                } else {
                    suggestions.push(suggestion);
                }
            }
        }

        suggestions.sort_by_key(|s| std::cmp::Reverse(s.confidence));
        ignored.sort_by_key(|s| std::cmp::Reverse(s.confidence));
        (suggestions, ignored)
    }

    fn group_by_payee(&self) -> HashMap<String, Vec<&'a Transaction>> {
        let mut groups: HashMap<String, Vec<&'a Transaction>> = HashMap::new();

        for txn in self.transactions {
            if self.matched_transaction_ids.contains(&txn.id) {
                continue;
            }

            let date = match parse_date(&txn.date) {
                Some(d) => d,
                None => continue,
            };

            if date < self.cutoff_date {
                continue;
            }

            let normalized = normalize_payee(&txn.description);
            groups.entry(normalized).or_default().push(txn);
        }

        self.merge_similar_groups(groups)
    }

    fn merge_similar_groups(
        &self,
        groups: HashMap<String, Vec<&'a Transaction>>,
    ) -> HashMap<String, Vec<&'a Transaction>> {
        let mut merged: HashMap<String, Vec<&'a Transaction>> = HashMap::new();
        let keys: Vec<_> = groups.keys().cloned().collect();

        for key in &keys {
            if merged.contains_key(key) {
                continue;
            }

            let mut combined: Vec<&'a Transaction> = groups.get(key).cloned().unwrap_or_default();
            let mut merged_key = key.clone();

            for other_key in &keys {
                if key == other_key || merged.contains_key(other_key) {
                    continue;
                }

                if payee_similarity(key, other_key) >= PAYEE_SIMILARITY_THRESHOLD {
                    if let Some(other_txns) = groups.get(other_key) {
                        combined.extend(other_txns.iter().copied());
                    }
                    if other_key.len() < merged_key.len() {
                        merged_key = other_key.clone();
                    }
                }
            }

            merged.insert(merged_key, combined);
        }

        merged
    }

    fn analyze_group(&self, txns: &[&Transaction]) -> Option<RecurringSuggestion> {
        let mut sorted: Vec<_> = txns.to_vec();
        sorted.sort_by(|a, b| a.date.cmp(&b.date));

        let dates: Vec<NaiveDate> = sorted.iter().filter_map(|t| parse_date(&t.date)).collect();

        if dates.len() < 3 {
            return None;
        }

        let intervals: Vec<i64> = dates.windows(2).map(|w| (w[1] - w[0]).num_days()).collect();

        let (pattern, interval_confidence) = self.detect_pattern(&intervals)?;
        let confidence = self.calculate_confidence(&sorted, &dates, interval_confidence);

        let last_date = dates.last()?;
        let avg_day = self.calculate_average_day_of_month(&dates);
        let next_date = self.calculate_next_date(last_date, &pattern, avg_day)?;

        self.build_suggestion(&sorted, pattern, next_date, confidence, avg_day)
    }

    fn calculate_confidence(
        &self,
        sorted: &[&Transaction],
        dates: &[NaiveDate],
        interval_confidence: u32,
    ) -> u32 {
        let (_, amount_variance) = self.calculate_amount_stats(sorted);
        let amount_confidence = ((1.0 - amount_variance) * 1000.0).max(0.0_f64) as u32;
        let occurrence_confidence = ((sorted.len() as f64 / 6.0).min(1.0) * 1000.0) as u32;
        let recency_confidence = dates
            .last()
            .map(|d| self.calculate_recency_confidence(d))
            .unwrap_or(0);

        (interval_confidence as f64 * 0.40
            + amount_confidence as f64 * 0.30
            + occurrence_confidence as f64 * 0.20
            + recency_confidence as f64 * 0.10) as u32
    }

    fn build_suggestion(
        &self,
        sorted: &[&Transaction],
        pattern: IntervalPattern,
        next_date: String,
        confidence: u32,
        avg_day: u8,
    ) -> Option<RecurringSuggestion> {
        let (mean_amount, amount_variance) = self.calculate_amount_stats(sorted);
        let category = most_common_value(
            sorted
                .iter()
                .map(|t| t.user_category.as_deref().unwrap_or(&t.category_name)),
        );
        let description = most_common_value(sorted.iter().map(|t| t.description.as_str()));
        let id = generate_suggestion_id(&description, &pattern);

        Some(RecurringSuggestion {
            id,
            description,
            category,
            mean_amount,
            amount_variance_pct: amount_variance * 100.0,
            recurrence: pattern.to_recurrence(Some(avg_day)),
            next_date,
            confidence,
        })
    }

    fn detect_pattern(&self, intervals: &[i64]) -> Option<(IntervalPattern, u32)> {
        let patterns = [
            IntervalPattern::Weekly,
            IntervalPattern::Biweekly,
            IntervalPattern::Monthly,
            IntervalPattern::Quarterly,
            IntervalPattern::Yearly,
        ];

        let mean_interval: f64 = intervals.iter().sum::<i64>() as f64 / intervals.len() as f64;
        let variance: f64 = intervals
            .iter()
            .map(|&i| (i as f64 - mean_interval).powi(2))
            .sum::<f64>()
            / intervals.len() as f64;
        let std_dev = variance.sqrt();

        let mut best_match: Option<(IntervalPattern, u32)> = None;

        for pattern in patterns {
            let target = pattern.target_days();
            let tolerance = pattern.tolerance();

            if (mean_interval - target).abs() <= tolerance && std_dev <= tolerance * 1.5 {
                let regularity = (1.0 - (std_dev / target).min(1.0)) * 1000.0;
                let confidence = regularity as u32;

                if best_match.is_none_or(|(_, best_conf)| confidence > best_conf) {
                    best_match = Some((pattern, confidence));
                }
            }
        }

        best_match
    }

    fn calculate_amount_stats(&self, txns: &[&Transaction]) -> (Decimal, f64) {
        let amounts: Vec<Decimal> = txns.iter().map(|t| t.amount).collect();
        let sum: Decimal = amounts.iter().copied().sum();
        let mean = sum / Decimal::from(amounts.len());

        let min = amounts.iter().copied().min().unwrap_or(Decimal::ZERO);
        let max = amounts.iter().copied().max().unwrap_or(Decimal::ZERO);

        let mean_f64 = mean.to_f64().unwrap_or(0.0);
        let variance_pct = if mean_f64.abs() > 0.01 {
            let max_deviation = (max - mean).abs().max((mean - min).abs());
            max_deviation.to_f64().unwrap_or(0.0) / mean_f64.abs()
        } else {
            0.0
        };

        (mean, variance_pct.min(1.0))
    }

    fn calculate_recency_confidence(&self, last_date: &NaiveDate) -> u32 {
        let days_ago = (self.today - *last_date).num_days();

        if days_ago <= 7 {
            1000
        } else if days_ago <= 30 {
            800
        } else if days_ago <= 90 {
            600
        } else if days_ago <= 180 {
            400
        } else {
            200
        }
    }

    fn calculate_average_day_of_month(&self, dates: &[NaiveDate]) -> u8 {
        let sum: u32 = dates.iter().map(|d| d.day()).sum();
        (sum / dates.len() as u32).min(28) as u8
    }

    fn calculate_next_date(
        &self,
        last_date: &NaiveDate,
        pattern: &IntervalPattern,
        avg_day: u8,
    ) -> Option<String> {
        pattern
            .to_recurrence(Some(avg_day))
            .calculate_next_date(&last_date.format("%Y-%m-%d").to_string())
    }

    fn matches_existing_schedule(&self, description: &str) -> bool {
        for schedule in self.existing_schedules {
            if payee_similarity(description, &schedule.description) >= PAYEE_SIMILARITY_THRESHOLD {
                return true;
            }
        }
        false
    }
}

fn normalize_payee(payee: &str) -> String {
    payee.to_lowercase().trim().to_string()
}

fn parse_date(date_str: &str) -> Option<NaiveDate> {
    let date_part = date_str.get(..10)?;
    NaiveDate::parse_from_str(date_part, "%Y-%m-%d").ok()
}

fn most_common_value<'a>(iter: impl Iterator<Item = &'a str>) -> String {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for val in iter {
        *counts.entry(val).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(val, _)| val.to_string())
        .unwrap_or_default()
}

fn generate_suggestion_id(description: &str, pattern: &IntervalPattern) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    normalize_payee(description).hash(&mut hasher);
    pattern.display().hash(&mut hasher);
    format!("rec_{:016x}", hasher.finish())
}

impl RecurringSuggestion {
    /// Formats the amount with optional variance indicator.
    pub fn variance_display(&self) -> String {
        if self.amount_variance_pct < 1.0 {
            format!("{:.0}", self.mean_amount)
        } else {
            format!("{:.0} ±{:.0}%", self.mean_amount, self.amount_variance_pct)
        }
    }

    /// Formats the confidence as a percentage.
    pub fn confidence_display(&self) -> String {
        format!("{}%", self.confidence / 10)
    }

    /// Returns the display string for the recurrence pattern.
    pub fn recurrence_display(&self) -> String {
        self.recurrence.display()
    }
}

#[cfg(test)]
mod tests;
