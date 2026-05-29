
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
    let detector =
        RecurringDetector::new(&txns, matched, &[], HashSet::new()).with_reference_date(ref_date());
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
