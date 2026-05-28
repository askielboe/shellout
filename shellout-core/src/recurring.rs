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

        suggestions.sort_by(|a, b| b.confidence.cmp(&a.confidence));
        ignored.sort_by(|a, b| b.confidence.cmp(&a.confidence));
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
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    /// Fixed "today" for detection tests so results don't drift as the real
    /// clock advances. Chosen so all test transaction dates fall within the
    /// 12-month recency window.
    fn ref_date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 1, 10).unwrap()
    }

    fn tx(id: &str, date: &str, description: &str, amount: Decimal) -> Transaction {
        Transaction {
            id: id.into(),
            account_name: "Test".into(),
            date: date.into(),
            description: description.into(),
            category_name: "Subscriptions".into(),
            user_category: None,
            amount,
            balance: Decimal::ZERO,
            currency: "DKK".into(),
            cleared: false,
            next_month: false,
            notes: None,
        }
    }

    #[test]
    fn test_detect_monthly_pattern() {
        let txns = vec![
            tx("1", "2025-10-15", "Netflix", dec!(-99)),
            tx("2", "2025-11-15", "Netflix", dec!(-99)),
            tx("3", "2025-12-15", "Netflix", dec!(-99)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].description, "Netflix");
        assert!(matches!(suggestions[0].recurrence, Recurrence::Monthly(_)));
    }

    #[test]
    fn test_detect_weekly_pattern() {
        let txns = vec![
            tx("1", "2025-12-01", "Weekly Sub", dec!(-50)),
            tx("2", "2025-12-08", "Weekly Sub", dec!(-50)),
            tx("3", "2025-12-15", "Weekly Sub", dec!(-50)),
            tx("4", "2025-12-22", "Weekly Sub", dec!(-50)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].description, "Weekly Sub");
    }

    #[test]
    fn test_minimum_occurrences() {
        let txns = vec![
            tx("1", "2025-11-15", "TwoTimer", dec!(-99)),
            tx("2", "2025-12-15", "TwoTimer", dec!(-99)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        assert!(suggestions.is_empty());
    }

    #[test]
    fn test_excludes_matched_transactions() {
        let txns = vec![
            tx("1", "2025-10-15", "Netflix", dec!(-99)),
            tx("2", "2025-11-15", "Netflix", dec!(-99)),
            tx("3", "2025-12-15", "Netflix", dec!(-99)),
        ];

        let matched: HashSet<String> = vec!["1".to_string()].into_iter().collect();
        let detector = RecurringDetector::new(&txns, matched, &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        assert!(suggestions.is_empty());
    }

    #[test]
    fn test_excludes_existing_schedules() {
        let txns = vec![
            tx("1", "2025-10-15", "Netflix", dec!(-99)),
            tx("2", "2025-11-15", "Netflix", dec!(-99)),
            tx("3", "2025-12-15", "Netflix", dec!(-99)),
        ];

        let schedules = vec![ScheduledTransaction {
            id: "s1".to_string(),
            description: "Netflix".to_string(),
            category: "Streaming".to_string(),
            amount: dec!(-99),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2026-01-15".to_string(),
            created_at: "2025-01-01".to_string(),
        }];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &schedules, HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, ignored) = detector.detect();

        assert!(suggestions.is_empty());
        assert!(ignored.is_empty());
    }

    #[test]
    fn test_excludes_existing_schedules_fuzzy_match() {
        let txns = vec![
            tx("1", "2025-10-15", "Volkswagen Semler Finans", dec!(-2500)),
            tx("2", "2025-11-15", "Volkswagen Semler Finans", dec!(-2500)),
            tx("3", "2025-12-15", "Volkswagen Semler Finans", dec!(-2500)),
        ];

        let schedules = vec![ScheduledTransaction {
            id: "s1".to_string(),
            description: "VOLKSWAGEN SEMLER FINANS".to_string(),
            category: "Car".to_string(),
            amount: dec!(-2500),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2026-01-15".to_string(),
            created_at: "2025-01-01".to_string(),
        }];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &schedules, HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, ignored) = detector.detect();

        assert!(
            suggestions.is_empty(),
            "Should exclude suggestions matching existing schedules (case-insensitive)"
        );
        assert!(ignored.is_empty());
    }

    #[test]
    fn test_returns_ignored_suggestions() {
        let txns = vec![
            tx("1", "2025-10-15", "Netflix", dec!(-99)),
            tx("2", "2025-11-15", "Netflix", dec!(-99)),
            tx("3", "2025-12-15", "Netflix", dec!(-99)),
        ];

        let ignored_ids: HashSet<String> =
            vec![generate_suggestion_id("Netflix", &IntervalPattern::Monthly)]
                .into_iter()
                .collect();

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], ignored_ids)
            .with_reference_date(ref_date());
        let (suggestions, ignored) = detector.detect();

        assert!(suggestions.is_empty());
        assert_eq!(ignored.len(), 1);
        assert_eq!(ignored[0].description, "Netflix");
    }

    #[test]
    fn test_amount_variance_calculation() {
        let txns = vec![
            tx("1", "2025-10-15", "Variable", dec!(-100)),
            tx("2", "2025-11-15", "Variable", dec!(-105)),
            tx("3", "2025-12-15", "Variable", dec!(-95)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert!(suggestions[0].amount_variance_pct > 0.0);
        assert!(suggestions[0].amount_variance_pct < 10.0);
    }

    #[test]
    fn test_confidence_sorting() {
        let txns = vec![
            tx("1", "2025-10-15", "Regular", dec!(-100)),
            tx("2", "2025-11-15", "Regular", dec!(-100)),
            tx("3", "2025-12-15", "Regular", dec!(-100)),
            tx("4", "2025-10-01", "Irregular", dec!(-50)),
            tx("5", "2025-11-05", "Irregular", dec!(-55)),
            tx("6", "2025-12-10", "Irregular", dec!(-45)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        if suggestions.len() >= 2 {
            assert!(suggestions[0].confidence >= suggestions[1].confidence);
        }
    }

    #[test]
    fn test_variance_display() {
        let suggestion = RecurringSuggestion {
            id: "test".to_string(),
            description: "Test".to_string(),
            category: "Test".to_string(),
            mean_amount: dec!(-100),
            amount_variance_pct: 5.0,
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-01-15".to_string(),
            confidence: 850,
        };

        assert_eq!(suggestion.variance_display(), "-100 ±5%");
        assert_eq!(suggestion.confidence_display(), "85%");
    }

    #[test]
    fn test_zero_variance_display() {
        let suggestion = RecurringSuggestion {
            id: "test".to_string(),
            description: "Test".to_string(),
            category: "Test".to_string(),
            mean_amount: dec!(-100),
            amount_variance_pct: 0.0,
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-01-15".to_string(),
            confidence: 1000,
        };

        assert_eq!(suggestion.variance_display(), "-100");
    }

    #[test]
    fn test_normalize_payee() {
        assert_eq!(normalize_payee("  Netflix  "), "netflix");
        assert_eq!(normalize_payee("SPOTIFY"), "spotify");
    }

    #[test]
    fn test_parse_date_valid() {
        assert_eq!(
            parse_date("2025-12-15"),
            Some(NaiveDate::from_ymd_opt(2025, 12, 15).unwrap())
        );
    }

    #[test]
    fn test_parse_date_with_time() {
        assert_eq!(
            parse_date("2025-12-15T10:30:00"),
            Some(NaiveDate::from_ymd_opt(2025, 12, 15).unwrap())
        );
    }

    #[test]
    fn test_parse_date_short_string() {
        assert_eq!(parse_date("2025"), None);
        assert_eq!(parse_date(""), None);
    }

    #[test]
    fn test_parse_date_invalid() {
        assert_eq!(parse_date("not-a-date"), None);
    }

    #[test]
    fn test_fuzzy_payee_grouping() {
        let txns = vec![
            tx("1", "2025-10-15", "NETTO", dec!(-100)),
            tx("2", "2025-11-15", "NETTO", dec!(-100)),
            tx("3", "2025-12-15", "NETTO", dec!(-100)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].description, "NETTO");
    }

    #[test]
    fn test_detect_biweekly_pattern() {
        let txns = vec![
            tx("1", "2025-11-01", "Biweekly Payment", dec!(-200)),
            tx("2", "2025-11-15", "Biweekly Payment", dec!(-200)),
            tx("3", "2025-11-29", "Biweekly Payment", dec!(-200)),
            tx("4", "2025-12-13", "Biweekly Payment", dec!(-200)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert!(matches!(suggestions[0].recurrence, Recurrence::Biweekly));
    }

    #[test]
    fn test_detect_quarterly_pattern() {
        let txns = vec![
            tx("1", "2025-01-15", "Quarterly Bill", dec!(-500)),
            tx("2", "2025-04-15", "Quarterly Bill", dec!(-500)),
            tx("3", "2025-07-15", "Quarterly Bill", dec!(-500)),
            tx("4", "2025-10-15", "Quarterly Bill", dec!(-500)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert!(matches!(suggestions[0].recurrence, Recurrence::Quarterly));
    }

    #[test]
    fn test_yearly_interval_detection() {
        let intervals = vec![365, 366, 364];
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let result = detector.detect_pattern(&intervals);

        assert!(result.is_some());
        let (pattern, _) = result.unwrap();
        assert_eq!(pattern, IntervalPattern::Yearly);
    }

    #[test]
    fn test_weekly_recurrence_detected() {
        let txns = vec![
            tx("1", "2025-12-01", "Weekly", dec!(-50)),
            tx("2", "2025-12-08", "Weekly", dec!(-50)),
            tx("3", "2025-12-15", "Weekly", dec!(-50)),
            tx("4", "2025-12-22", "Weekly", dec!(-50)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert!(matches!(suggestions[0].recurrence, Recurrence::Weekly));
    }

    #[test]
    fn test_most_common_value() {
        let values = vec!["a", "b", "a", "c", "a"];
        assert_eq!(most_common_value(values.into_iter()), "a");
    }

    #[test]
    fn test_most_common_value_empty() {
        let values: Vec<&str> = vec![];
        assert_eq!(most_common_value(values.into_iter()), "");
    }

    #[test]
    fn test_excludes_old_transactions() {
        let txns = vec![
            tx("1", "2020-01-15", "Old Payment", dec!(-100)),
            tx("2", "2020-02-15", "Old Payment", dec!(-100)),
            tx("3", "2020-03-15", "Old Payment", dec!(-100)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let (suggestions, _) = detector.detect();

        assert!(suggestions.is_empty());
    }

    // Tests for IntervalPattern
    #[test]
    fn test_interval_pattern_tolerance_values() {
        assert_eq!(IntervalPattern::Weekly.tolerance(), 2.0);
        assert_eq!(IntervalPattern::Biweekly.tolerance(), 3.0);
        assert_eq!(IntervalPattern::Monthly.tolerance(), 5.0);
        assert_eq!(IntervalPattern::Quarterly.tolerance(), 10.0);
        assert_eq!(IntervalPattern::Yearly.tolerance(), 15.0);
    }

    #[test]
    fn test_interval_pattern_target_days() {
        assert_eq!(IntervalPattern::Weekly.target_days(), 7.0);
        assert_eq!(IntervalPattern::Biweekly.target_days(), 14.0);
        assert_eq!(IntervalPattern::Monthly.target_days(), 30.0);
        assert_eq!(IntervalPattern::Quarterly.target_days(), 91.0);
        assert_eq!(IntervalPattern::Yearly.target_days(), 365.0);
    }

    #[test]
    fn test_interval_pattern_display() {
        assert_eq!(IntervalPattern::Weekly.display(), "Weekly");
        assert_eq!(IntervalPattern::Biweekly.display(), "Bi-weekly");
        assert_eq!(IntervalPattern::Monthly.display(), "Monthly");
        assert_eq!(IntervalPattern::Quarterly.display(), "Quarterly");
        assert_eq!(IntervalPattern::Yearly.display(), "Yearly");
    }

    #[test]
    fn test_interval_pattern_to_recurrence() {
        assert!(matches!(
            IntervalPattern::Weekly.to_recurrence(None),
            Recurrence::Weekly
        ));
        assert!(matches!(
            IntervalPattern::Biweekly.to_recurrence(None),
            Recurrence::Biweekly
        ));
        assert!(matches!(
            IntervalPattern::Monthly.to_recurrence(Some(15)),
            Recurrence::Monthly(15)
        ));
        // Day clamped to 28
        assert!(matches!(
            IntervalPattern::Monthly.to_recurrence(Some(31)),
            Recurrence::Monthly(28)
        ));
        assert!(matches!(
            IntervalPattern::Monthly.to_recurrence(None),
            Recurrence::Monthly(15)
        ));
        assert!(matches!(
            IntervalPattern::Quarterly.to_recurrence(None),
            Recurrence::Quarterly
        ));
        assert!(matches!(
            IntervalPattern::Yearly.to_recurrence(None),
            Recurrence::Yearly
        ));
    }

    // Tests for detect_pattern
    #[test]
    fn test_detect_pattern_weekly() {
        let intervals = vec![7, 7, 7, 7];
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let result = detector.detect_pattern(&intervals);
        assert!(result.is_some());
        let (pattern, confidence) = result.unwrap();
        assert_eq!(pattern, IntervalPattern::Weekly);
        assert!(
            confidence > 900,
            "Expected high confidence for exact intervals"
        );
    }

    #[test]
    fn test_detect_pattern_monthly_with_variance() {
        let intervals = vec![28, 31, 30, 29, 32];
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let result = detector.detect_pattern(&intervals);
        assert!(result.is_some());
        let (pattern, _) = result.unwrap();
        assert_eq!(pattern, IntervalPattern::Monthly);
    }

    #[test]
    fn test_detect_pattern_no_match() {
        let intervals = vec![5, 15, 45, 3, 100];
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let result = detector.detect_pattern(&intervals);
        assert!(result.is_none());
    }

    #[test]
    fn test_detect_pattern_biweekly() {
        let intervals = vec![14, 14, 14];
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let result = detector.detect_pattern(&intervals);
        assert!(result.is_some());
        let (pattern, _) = result.unwrap();
        assert_eq!(pattern, IntervalPattern::Biweekly);
    }

    #[test]
    fn test_detect_pattern_quarterly() {
        let intervals = vec![91, 92, 90];
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let result = detector.detect_pattern(&intervals);
        assert!(result.is_some());
        let (pattern, _) = result.unwrap();
        assert_eq!(pattern, IntervalPattern::Quarterly);
    }

    // Tests for calculate_recency_confidence
    #[test]
    fn test_recency_confidence_boundaries() {
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let today = chrono::Local::now().date_naive();

        let recent = today - chrono::Duration::days(5);
        assert_eq!(detector.calculate_recency_confidence(&recent), 1000);

        let seven_days = today - chrono::Duration::days(7);
        assert_eq!(detector.calculate_recency_confidence(&seven_days), 1000);

        let eight_days = today - chrono::Duration::days(8);
        assert_eq!(detector.calculate_recency_confidence(&eight_days), 800);

        let thirty_days = today - chrono::Duration::days(30);
        assert_eq!(detector.calculate_recency_confidence(&thirty_days), 800);

        let thirty_one_days = today - chrono::Duration::days(31);
        assert_eq!(detector.calculate_recency_confidence(&thirty_one_days), 600);

        let ninety_days = today - chrono::Duration::days(90);
        assert_eq!(detector.calculate_recency_confidence(&ninety_days), 600);

        let ninety_one_days = today - chrono::Duration::days(91);
        assert_eq!(detector.calculate_recency_confidence(&ninety_one_days), 400);

        let one_eighty_days = today - chrono::Duration::days(180);
        assert_eq!(detector.calculate_recency_confidence(&one_eighty_days), 400);

        let one_eighty_one_days = today - chrono::Duration::days(181);
        assert_eq!(
            detector.calculate_recency_confidence(&one_eighty_one_days),
            200
        );
    }

    // Tests for calculate_average_day_of_month
    #[test]
    fn test_calculate_average_day_of_month() {
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());

        let dates = vec![
            NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
            NaiveDate::from_ymd_opt(2025, 2, 15).unwrap(),
            NaiveDate::from_ymd_opt(2025, 3, 15).unwrap(),
        ];
        assert_eq!(detector.calculate_average_day_of_month(&dates), 15);

        let dates2 = vec![
            NaiveDate::from_ymd_opt(2025, 1, 10).unwrap(),
            NaiveDate::from_ymd_opt(2025, 2, 20).unwrap(),
            NaiveDate::from_ymd_opt(2025, 3, 30).unwrap(),
        ];
        assert_eq!(detector.calculate_average_day_of_month(&dates2), 20);

        let dates3 = vec![
            NaiveDate::from_ymd_opt(2025, 1, 31).unwrap(),
            NaiveDate::from_ymd_opt(2025, 2, 28).unwrap(),
            NaiveDate::from_ymd_opt(2025, 3, 31).unwrap(),
        ];
        assert_eq!(detector.calculate_average_day_of_month(&dates3), 28);
    }

    // Tests for calculate_next_date
    #[test]
    fn test_calculate_next_date_weekly() {
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let last_date = NaiveDate::from_ymd_opt(2025, 12, 25).unwrap();

        let result = detector.calculate_next_date(&last_date, &IntervalPattern::Weekly, 15);
        assert_eq!(result, Some("2026-01-01".to_string()));
    }

    #[test]
    fn test_calculate_next_date_biweekly() {
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let last_date = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();

        let result = detector.calculate_next_date(&last_date, &IntervalPattern::Biweekly, 15);
        assert_eq!(result, Some("2026-01-03".to_string()));
    }

    #[test]
    fn test_calculate_next_date_monthly_year_overflow() {
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let last_date = NaiveDate::from_ymd_opt(2025, 12, 15).unwrap();

        let result = detector.calculate_next_date(&last_date, &IntervalPattern::Monthly, 15);
        assert_eq!(result, Some("2026-01-15".to_string()));
    }

    #[test]
    fn test_calculate_next_date_quarterly_year_overflow() {
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let last_date = NaiveDate::from_ymd_opt(2025, 11, 15).unwrap();

        let result = detector.calculate_next_date(&last_date, &IntervalPattern::Quarterly, 15);
        assert_eq!(result, Some("2026-02-15".to_string()));
    }

    #[test]
    fn test_calculate_next_date_yearly() {
        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let last_date = NaiveDate::from_ymd_opt(2025, 6, 15).unwrap();

        let result = detector.calculate_next_date(&last_date, &IntervalPattern::Yearly, 15);
        assert_eq!(result, Some("2026-06-15".to_string()));
    }

    // Tests for generate_suggestion_id
    #[test]
    fn test_generate_suggestion_id_consistency() {
        let id1 = generate_suggestion_id("Netflix", &IntervalPattern::Monthly);
        let id2 = generate_suggestion_id("Netflix", &IntervalPattern::Monthly);
        assert_eq!(id1, id2, "Same inputs should produce same ID");

        let id3 = generate_suggestion_id("netflix", &IntervalPattern::Monthly);
        assert_eq!(id1, id3, "Should be case-insensitive");
    }

    #[test]
    fn test_generate_suggestion_id_different_patterns() {
        let id1 = generate_suggestion_id("Netflix", &IntervalPattern::Monthly);
        let id2 = generate_suggestion_id("Netflix", &IntervalPattern::Weekly);
        assert_ne!(id1, id2, "Different patterns should produce different IDs");
    }

    #[test]
    fn test_generate_suggestion_id_format() {
        let id = generate_suggestion_id("Test", &IntervalPattern::Monthly);
        assert!(id.starts_with("rec_"));
        assert_eq!(id.len(), 20); // "rec_" + 16 hex chars
    }

    // Tests for RecurringSuggestion methods
    #[test]
    fn test_recurrence_display() {
        let suggestion = RecurringSuggestion {
            id: "test".to_string(),
            description: "Test".to_string(),
            category: "Test".to_string(),
            mean_amount: dec!(-100),
            amount_variance_pct: 5.0,
            recurrence: Recurrence::Weekly,
            next_date: "2025-01-15".to_string(),
            confidence: 850,
        };
        assert_eq!(suggestion.recurrence_display(), "Weekly");

        let suggestion2 = RecurringSuggestion {
            recurrence: Recurrence::Monthly(15),
            ..suggestion.clone()
        };
        assert_eq!(suggestion2.recurrence_display(), "Monthly");
    }

    #[test]
    fn test_variance_display_boundary() {
        let suggestion = RecurringSuggestion {
            id: "test".to_string(),
            description: "Test".to_string(),
            category: "Test".to_string(),
            mean_amount: dec!(-100),
            amount_variance_pct: 1.0,
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-01-15".to_string(),
            confidence: 850,
        };
        assert_eq!(suggestion.variance_display(), "-100 ±1%");
    }

    #[test]
    fn test_variance_display_just_under_threshold() {
        let suggestion = RecurringSuggestion {
            id: "test".to_string(),
            description: "Test".to_string(),
            category: "Test".to_string(),
            mean_amount: dec!(-100),
            amount_variance_pct: 0.99,
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-01-15".to_string(),
            confidence: 850,
        };
        assert_eq!(suggestion.variance_display(), "-100");
    }

    // Tests for amount_stats calculation
    #[test]
    fn test_calculate_amount_stats() {
        let txns = vec![
            tx("1", "2025-10-15", "Test", dec!(-100)),
            tx("2", "2025-11-15", "Test", dec!(-100)),
            tx("3", "2025-12-15", "Test", dec!(-100)),
        ];
        let refs: Vec<&Transaction> = txns.iter().collect();

        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let (mean, variance) = detector.calculate_amount_stats(&refs);

        assert_eq!(mean, dec!(-100));
        assert_eq!(variance, 0.0);
    }

    #[test]
    fn test_calculate_amount_stats_with_variance() {
        let txns = vec![
            tx("1", "2025-10-15", "Test", dec!(-90)),
            tx("2", "2025-11-15", "Test", dec!(-100)),
            tx("3", "2025-12-15", "Test", dec!(-110)),
        ];
        let refs: Vec<&Transaction> = txns.iter().collect();

        let detector = RecurringDetector::new(&[], HashSet::new(), &[], HashSet::new());
        let (mean, variance) = detector.calculate_amount_stats(&refs);

        assert_eq!(mean, dec!(-100));
        assert!((variance - 0.1).abs() < 0.001);
    }

    // Tests for merge_similar_groups
    #[test]
    fn test_merge_similar_groups_exact_match() {
        let txns = vec![
            tx("1", "2025-10-15", "NETTO", dec!(-100)),
            tx("2", "2025-11-15", "NETTO", dec!(-100)),
            tx("3", "2025-12-15", "NETTO", dec!(-100)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let groups = detector.group_by_payee();

        assert_eq!(groups.len(), 1);
        assert!(groups.contains_key("netto"));
    }

    #[test]
    fn test_merge_similar_groups_no_merge_different_payees() {
        let txns = vec![
            tx("1", "2025-10-15", "NETTO", dec!(-100)),
            tx("2", "2025-11-15", "NETTO", dec!(-100)),
            tx("3", "2025-12-15", "NETTO", dec!(-100)),
            tx("4", "2025-10-15", "Shell", dec!(-50)),
            tx("5", "2025-11-15", "Shell", dec!(-50)),
            tx("6", "2025-12-15", "Shell", dec!(-50)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new())
            .with_reference_date(ref_date());
        let groups = detector.group_by_payee();

        assert_eq!(groups.len(), 2);
    }
}
