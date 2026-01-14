use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use rust_decimal::prelude::*;

use crate::models::{Recurrence, ScheduledTransaction, Transaction};
use crate::picker::fuzzy_score;

#[derive(Clone, Debug)]
pub struct RecurringSuggestion {
    pub id: String,
    pub description: String,
    pub category: String,
    pub mean_amount: Decimal,
    pub min_amount: Decimal,
    pub max_amount: Decimal,
    pub amount_variance_pct: f64,
    pub recurrence: Recurrence,
    pub next_date: String,
    pub confidence: u32,
    pub occurrence_count: usize,
    pub matched_transaction_ids: Vec<String>,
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

    fn to_recurrence(&self, day_of_month: Option<u8>) -> Recurrence {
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

pub struct RecurringDetector<'a> {
    transactions: &'a [Transaction],
    matched_transaction_ids: HashSet<String>,
    existing_schedules: &'a [ScheduledTransaction],
    ignored_suggestion_ids: HashSet<String>,
    cutoff_date: NaiveDate,
}

impl<'a> RecurringDetector<'a> {
    pub fn new(
        transactions: &'a [Transaction],
        matched_transaction_ids: HashSet<String>,
        existing_schedules: &'a [ScheduledTransaction],
        ignored_suggestion_ids: HashSet<String>,
    ) -> Self {
        let cutoff_date = chrono::Local::now().date_naive() - chrono::Duration::days(365);
        Self {
            transactions,
            matched_transaction_ids,
            existing_schedules,
            ignored_suggestion_ids,
            cutoff_date,
        }
    }

    pub fn detect(&self) -> Vec<RecurringSuggestion> {
        let groups = self.group_by_payee();
        let mut suggestions = Vec::new();

        for (_, txns) in groups {
            if txns.len() < 3 {
                continue;
            }

            if let Some(suggestion) = self.analyze_group(&txns) {
                if !self.ignored_suggestion_ids.contains(&suggestion.id) {
                    if !self.matches_existing_schedule(&suggestion.description) {
                        suggestions.push(suggestion);
                    }
                }
            }
        }

        suggestions.sort_by(|a, b| b.confidence.cmp(&a.confidence));
        suggestions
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

                if calculate_fuzzy_similarity(key, other_key) >= 80 {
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

        let dates: Vec<NaiveDate> = sorted
            .iter()
            .filter_map(|t| parse_date(&t.date))
            .collect();

        if dates.len() < 3 {
            return None;
        }

        let intervals: Vec<i64> = dates
            .windows(2)
            .map(|w| (w[1] - w[0]).num_days())
            .collect();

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
        let (_, _, _, amount_variance) = self.calculate_amount_stats(sorted);
        let amount_confidence = ((1.0 - amount_variance) * 1000.0).max(0.0) as u32;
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
        let (mean_amount, min_amount, max_amount, amount_variance) =
            self.calculate_amount_stats(sorted);
        let category = most_common_value(sorted.iter().map(|t| {
            t.user_category.as_deref().unwrap_or(&t.category_name)
        }));
        let description = most_common_value(sorted.iter().map(|t| t.description.as_str()));
        let id = generate_suggestion_id(&description, &pattern);

        Some(RecurringSuggestion {
            id,
            description,
            category,
            mean_amount,
            min_amount,
            max_amount,
            amount_variance_pct: amount_variance * 100.0,
            recurrence: pattern.to_recurrence(Some(avg_day)),
            next_date,
            confidence,
            occurrence_count: sorted.len(),
            matched_transaction_ids: sorted.iter().map(|t| t.id.clone()).collect(),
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

                if best_match.is_none() || confidence > best_match.unwrap().1 {
                    best_match = Some((pattern, confidence));
                }
            }
        }

        best_match
    }

    fn calculate_amount_stats(&self, txns: &[&Transaction]) -> (Decimal, Decimal, Decimal, f64) {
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

        (mean, min, max, variance_pct.min(1.0))
    }

    fn calculate_recency_confidence(&self, last_date: &NaiveDate) -> u32 {
        let today = chrono::Local::now().date_naive();
        let days_ago = (today - *last_date).num_days();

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
        let next = match pattern {
            IntervalPattern::Weekly => *last_date + chrono::Duration::days(7),
            IntervalPattern::Biweekly => *last_date + chrono::Duration::days(14),
            IntervalPattern::Monthly => {
                let (mut year, mut month) = (last_date.year(), last_date.month());
                month += 1;
                if month > 12 {
                    month = 1;
                    year += 1;
                }
                let day = (avg_day as u32).min(28);
                NaiveDate::from_ymd_opt(year, month, day)?
            }
            IntervalPattern::Quarterly => {
                let (mut year, mut month) = (last_date.year(), last_date.month());
                month += 3;
                if month > 12 {
                    month -= 12;
                    year += 1;
                }
                let day = last_date.day().min(28);
                NaiveDate::from_ymd_opt(year, month, day)?
            }
            IntervalPattern::Yearly => {
                let year = last_date.year() + 1;
                NaiveDate::from_ymd_opt(year, last_date.month(), last_date.day().min(28))?
            }
        };

        Some(next.format("%Y-%m-%d").to_string())
    }

    fn matches_existing_schedule(&self, description: &str) -> bool {
        let normalized = normalize_payee(description);
        for schedule in self.existing_schedules {
            let schedule_normalized = normalize_payee(&schedule.description);
            if normalized == schedule_normalized {
                return true;
            }
            if calculate_fuzzy_similarity(&normalized, &schedule_normalized) >= 80 {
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

fn calculate_fuzzy_similarity(a: &str, b: &str) -> u32 {
    match fuzzy_score(a, b) {
        Some(score) => {
            let max_len = a.len().max(b.len()) as u32;
            if max_len > 0 {
                (score as f64 / max_len as f64 * 100.0) as u32
            } else {
                0
            }
        }
        None => 0,
    }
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
    pub fn variance_display(&self) -> String {
        if self.amount_variance_pct < 1.0 {
            format!("{:.0}", self.mean_amount)
        } else {
            format!("{:.0} ±{:.0}%", self.mean_amount, self.amount_variance_pct)
        }
    }

    pub fn confidence_display(&self) -> String {
        format!("{}%", self.confidence / 10)
    }

    pub fn recurrence_display(&self) -> String {
        self.recurrence.display()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn make_transaction(id: &str, date: &str, description: &str, amount: Decimal) -> Transaction {
        Transaction {
            id: id.to_string(),
            account_name: "Test".to_string(),
            date: date.to_string(),
            description: description.to_string(),
            category_name: "Subscriptions".to_string(),
            user_category: None,
            amount,
            balance: Decimal::ZERO,
            currency: "DKK".to_string(),
            cleared: false,
            reconciled: false,
            next_month: false,
        }
    }

    #[test]
    fn test_detect_monthly_pattern() {
        let txns = vec![
            make_transaction("1", "2025-10-15", "Netflix", dec!(-99)),
            make_transaction("2", "2025-11-15", "Netflix", dec!(-99)),
            make_transaction("3", "2025-12-15", "Netflix", dec!(-99)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new());
        let suggestions = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].description, "Netflix");
        assert!(matches!(suggestions[0].recurrence, Recurrence::Monthly(_)));
    }

    #[test]
    fn test_detect_weekly_pattern() {
        let txns = vec![
            make_transaction("1", "2025-12-01", "Weekly Sub", dec!(-50)),
            make_transaction("2", "2025-12-08", "Weekly Sub", dec!(-50)),
            make_transaction("3", "2025-12-15", "Weekly Sub", dec!(-50)),
            make_transaction("4", "2025-12-22", "Weekly Sub", dec!(-50)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new());
        let suggestions = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].description, "Weekly Sub");
    }

    #[test]
    fn test_minimum_occurrences() {
        let txns = vec![
            make_transaction("1", "2025-11-15", "TwoTimer", dec!(-99)),
            make_transaction("2", "2025-12-15", "TwoTimer", dec!(-99)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new());
        let suggestions = detector.detect();

        assert!(suggestions.is_empty());
    }

    #[test]
    fn test_excludes_matched_transactions() {
        let txns = vec![
            make_transaction("1", "2025-10-15", "Netflix", dec!(-99)),
            make_transaction("2", "2025-11-15", "Netflix", dec!(-99)),
            make_transaction("3", "2025-12-15", "Netflix", dec!(-99)),
        ];

        let matched: HashSet<String> = vec!["1".to_string()].into_iter().collect();
        let detector = RecurringDetector::new(&txns, matched, &[], HashSet::new());
        let suggestions = detector.detect();

        assert!(suggestions.is_empty());
    }

    #[test]
    fn test_excludes_existing_schedules() {
        let txns = vec![
            make_transaction("1", "2025-10-15", "Netflix", dec!(-99)),
            make_transaction("2", "2025-11-15", "Netflix", dec!(-99)),
            make_transaction("3", "2025-12-15", "Netflix", dec!(-99)),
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

        let detector = RecurringDetector::new(&txns, HashSet::new(), &schedules, HashSet::new());
        let suggestions = detector.detect();

        assert!(suggestions.is_empty());
    }

    #[test]
    fn test_excludes_ignored_suggestions() {
        let txns = vec![
            make_transaction("1", "2025-10-15", "Netflix", dec!(-99)),
            make_transaction("2", "2025-11-15", "Netflix", dec!(-99)),
            make_transaction("3", "2025-12-15", "Netflix", dec!(-99)),
        ];

        let ignored: HashSet<String> = vec![generate_suggestion_id("Netflix", &IntervalPattern::Monthly)]
            .into_iter()
            .collect();

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], ignored);
        let suggestions = detector.detect();

        assert!(suggestions.is_empty());
    }

    #[test]
    fn test_amount_variance_calculation() {
        let txns = vec![
            make_transaction("1", "2025-10-15", "Variable", dec!(-100)),
            make_transaction("2", "2025-11-15", "Variable", dec!(-105)),
            make_transaction("3", "2025-12-15", "Variable", dec!(-95)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new());
        let suggestions = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert!(suggestions[0].amount_variance_pct > 0.0);
        assert!(suggestions[0].amount_variance_pct < 10.0);
    }

    #[test]
    fn test_confidence_sorting() {
        let txns = vec![
            make_transaction("1", "2025-10-15", "Regular", dec!(-100)),
            make_transaction("2", "2025-11-15", "Regular", dec!(-100)),
            make_transaction("3", "2025-12-15", "Regular", dec!(-100)),
            make_transaction("4", "2025-10-01", "Irregular", dec!(-50)),
            make_transaction("5", "2025-11-05", "Irregular", dec!(-55)),
            make_transaction("6", "2025-12-10", "Irregular", dec!(-45)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new());
        let suggestions = detector.detect();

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
            min_amount: dec!(-95),
            max_amount: dec!(-105),
            amount_variance_pct: 5.0,
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-01-15".to_string(),
            confidence: 850,
            occurrence_count: 3,
            matched_transaction_ids: vec![],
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
            min_amount: dec!(-100),
            max_amount: dec!(-100),
            amount_variance_pct: 0.0,
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-01-15".to_string(),
            confidence: 1000,
            occurrence_count: 3,
            matched_transaction_ids: vec![],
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
    fn test_calculate_fuzzy_similarity_exact() {
        assert!(calculate_fuzzy_similarity("netflix", "netflix") > 80);
    }

    #[test]
    fn test_calculate_fuzzy_similarity_contains() {
        let similarity = calculate_fuzzy_similarity("netto", "netto store 123");
        assert!(similarity > 0);
    }

    #[test]
    fn test_calculate_fuzzy_similarity_different() {
        let similarity = calculate_fuzzy_similarity("netflix", "spotify");
        assert!(similarity < 50);
    }

    #[test]
    fn test_fuzzy_payee_grouping() {
        let txns = vec![
            make_transaction("1", "2025-10-15", "NETTO", dec!(-100)),
            make_transaction("2", "2025-11-15", "NETTO", dec!(-100)),
            make_transaction("3", "2025-12-15", "NETTO", dec!(-100)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new());
        let suggestions = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].description, "NETTO");
    }

    #[test]
    fn test_detect_biweekly_pattern() {
        let txns = vec![
            make_transaction("1", "2025-11-01", "Biweekly Payment", dec!(-200)),
            make_transaction("2", "2025-11-15", "Biweekly Payment", dec!(-200)),
            make_transaction("3", "2025-11-29", "Biweekly Payment", dec!(-200)),
            make_transaction("4", "2025-12-13", "Biweekly Payment", dec!(-200)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new());
        let suggestions = detector.detect();

        assert_eq!(suggestions.len(), 1);
        assert!(matches!(suggestions[0].recurrence, Recurrence::Biweekly));
    }

    #[test]
    fn test_detect_quarterly_pattern() {
        let txns = vec![
            make_transaction("1", "2025-01-15", "Quarterly Bill", dec!(-500)),
            make_transaction("2", "2025-04-15", "Quarterly Bill", dec!(-500)),
            make_transaction("3", "2025-07-15", "Quarterly Bill", dec!(-500)),
            make_transaction("4", "2025-10-15", "Quarterly Bill", dec!(-500)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new());
        let suggestions = detector.detect();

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
            make_transaction("1", "2025-12-01", "Weekly", dec!(-50)),
            make_transaction("2", "2025-12-08", "Weekly", dec!(-50)),
            make_transaction("3", "2025-12-15", "Weekly", dec!(-50)),
            make_transaction("4", "2025-12-22", "Weekly", dec!(-50)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new());
        let suggestions = detector.detect();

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
            make_transaction("1", "2020-01-15", "Old Payment", dec!(-100)),
            make_transaction("2", "2020-02-15", "Old Payment", dec!(-100)),
            make_transaction("3", "2020-03-15", "Old Payment", dec!(-100)),
        ];

        let detector = RecurringDetector::new(&txns, HashSet::new(), &[], HashSet::new());
        let suggestions = detector.detect();

        assert!(suggestions.is_empty());
    }
}
