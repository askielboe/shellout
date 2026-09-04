use super::*;

#[test]
fn extract_month_cases() {
    for (date, expected) in [
        ("2024-03-15", "2024-03"),
        ("2024-03-15T10:30:00Z", "2024-03"),
        ("20", ""),
        ("", ""),
        ("123456æ", ""),
    ] {
        assert_eq!(extract_month(date), expected, "{date}");
    }
}

#[test]
fn increment_month_cases() {
    for (input, expected) in [
        ((2024, 1), (2024, 2)),
        ((2024, 6), (2024, 7)),
        ((2024, 11), (2024, 12)),
        ((2024, 12), (2025, 1)),
    ] {
        assert_eq!(increment_month(input.0, input.1), expected);
    }
}

#[test]
fn decrement_month_cases() {
    for (input, expected) in [((2024, 6), (2024, 5)), ((2024, 1), (2023, 12))] {
        assert_eq!(decrement_month(input.0, input.1), expected);
    }
}

#[test]
fn previous_month_cases() {
    for (month, expected) in [
        ("2024-06", Some("2024-05")),
        ("2024-01", Some("2023-12")),
        ("invalid", None),
        ("", None),
    ] {
        assert_eq!(previous_month(month).as_deref(), expected, "{month}");
    }
}

#[test]
fn parse_month_cases() {
    for (month, expected) in [
        ("2024-03", Some((2024, 3))),
        ("2024-3", Some((2024, 3))),
        ("202403", None),
        ("", None),
    ] {
        assert_eq!(parse_month(month), expected, "{month}");
    }
}

#[test]
fn future_month_cases() {
    for (month, current, expected) in [
        ("2024-04", "2024-03", true),
        ("2024-03", "2024-03", false),
        ("2024-02", "2024-03", false),
        ("2025-01", "2024-12", true),
    ] {
        assert_eq!(is_future_month(month, current), expected);
    }
}

#[test]
fn months_between_cases() {
    for (from, to, expected) in [
        ("2024-03", "2024-03", 0),
        ("2024-03", "2024-04", 1),
        ("2024-11", "2025-02", 3),
        ("2024-06", "2024-03", -3),
        ("2023-01", "2024-01", 12),
        ("invalid", "2024-03", 0),
        ("2024-03", "invalid", 0),
    ] {
        assert_eq!(months_between(from, to), expected, "{from} -> {to}");
    }
}

#[test]
fn month_helpers_obey_calendar_properties() {
    let months = ["1900-01", "1999-12", "2000-02", "2024-06", "2099-12"];

    for month in months {
        assert_eq!(months_between(month, month), 0);
        assert!(parse_month(month).is_some());
        assert_eq!(extract_month(&format!("{month}-28")), month);
    }

    for from in months {
        for to in months {
            assert_eq!(months_between(from, to), -months_between(to, from));
        }
    }
}

#[test]
fn generate_future_months_cases() {
    for (month, count, expected) in [
        ("2024-10", 3, vec!["2024-11", "2024-12", "2025-01"]),
        ("2024-12", 2, vec!["2025-01", "2025-02"]),
        ("invalid", 3, vec![]),
        ("2024-03", 0, vec![]),
    ] {
        assert_eq!(generate_future_months(month, count), expected, "{month}");
    }
}
