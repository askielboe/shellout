use chrono::Datelike;

use crate::models::Transaction;

/// Extracts the "YYYY-MM" month string from a date string.
pub fn extract_month(date: &str) -> String {
    date.get(0..7).unwrap_or("").to_string()
}

/// Increments a (year, month) pair by one month.
pub fn increment_month(year: i32, month: u32) -> (i32, u32) {
    if month >= 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    }
}

/// Decrements a (year, month) pair by one month.
pub fn decrement_month(year: i32, month: u32) -> (i32, u32) {
    if month <= 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    }
}

/// Returns the previous month string ("YYYY-MM") given a month string.
pub fn previous_month(month: &str) -> Option<String> {
    let (year, m) = parse_month(month)?;
    let (prev_year, prev_month) = decrement_month(year, m);
    Some(format!("{}-{:02}", prev_year, prev_month))
}

/// Parses a "YYYY-MM" string into (year, month).
pub fn parse_month(m: &str) -> Option<(i32, u32)> {
    let parts: Vec<&str> = m.split('-').collect();
    if parts.len() >= 2 {
        Some((parts[0].parse().ok()?, parts[1].parse().ok()?))
    } else {
        None
    }
}

/// Returns the current month as a "YYYY-MM" string.
pub fn current_month() -> String {
    let now = chrono::Local::now();
    format!("{}-{:02}", now.year(), now.month())
}

/// Generates `count` future months starting after `from_month`.
pub fn generate_future_months(from_month: &str, count: usize) -> Vec<String> {
    let Some((mut year, mut month)) = parse_month(from_month) else {
        return vec![];
    };

    let mut result = Vec::with_capacity(count);
    for _ in 0..count {
        (year, month) = increment_month(year, month);
        result.push(format!("{}-{:02}", year, month));
    }
    result
}

/// Builds a sorted list of all months that have transactions, plus 12 future months.
pub fn build_months_list(
    transactions: &[Transaction],
    archived: &[String],
    budget_start_date: Option<&str>,
) -> Vec<String> {
    let cur_month = current_month();

    let mut months: Vec<String> = transactions
        .iter()
        .filter(|t| !archived.contains(&t.account_name))
        .filter(|t| budget_start_date.is_none_or(|start| t.date.as_str() >= start))
        .map(|t| extract_month(&t.date))
        .collect();
    months.push(cur_month.clone());
    months.sort();
    months.dedup();

    let latest_month = months.last().cloned().unwrap_or(cur_month);
    let future_months = generate_future_months(&latest_month, 12);
    months.extend(future_months);
    months.dedup();

    months
}

/// Returns true if `month` is strictly after `current`.
pub fn is_future_month(month: &str, current: &str) -> bool {
    month > current
}

/// Returns the number of months between two "YYYY-MM" strings.
pub fn months_between(from: &str, to: &str) -> i32 {
    let Some((from_year, from_month)) = parse_month(from) else {
        return 0;
    };
    let Some((to_year, to_month)) = parse_month(to) else {
        return 0;
    };

    (to_year - from_year) * 12 + (to_month as i32 - from_month as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_month_basic() {
        assert_eq!(extract_month("2024-03-15"), "2024-03");
    }

    #[test]
    fn test_extract_month_with_time() {
        assert_eq!(extract_month("2024-03-15T10:30:00Z"), "2024-03");
    }

    #[test]
    fn test_extract_month_short_string() {
        assert_eq!(extract_month("20"), "");
    }

    #[test]
    fn test_extract_month_empty() {
        assert_eq!(extract_month(""), "");
    }

    #[test]
    fn test_increment_month_middle_of_year() {
        assert_eq!(increment_month(2024, 6), (2024, 7));
    }

    #[test]
    fn test_increment_month_november_to_december() {
        assert_eq!(increment_month(2024, 11), (2024, 12));
    }

    #[test]
    fn test_increment_month_december_to_january() {
        assert_eq!(increment_month(2024, 12), (2025, 1));
    }

    #[test]
    fn test_increment_month_january() {
        assert_eq!(increment_month(2024, 1), (2024, 2));
    }

    #[test]
    fn test_decrement_month_middle_of_year() {
        assert_eq!(decrement_month(2024, 6), (2024, 5));
    }

    #[test]
    fn test_decrement_month_january_wraps_to_december() {
        assert_eq!(decrement_month(2024, 1), (2023, 12));
    }

    #[test]
    fn test_previous_month_middle_of_year() {
        assert_eq!(previous_month("2024-06"), Some("2024-05".to_string()));
    }

    #[test]
    fn test_previous_month_january_wraps_to_december() {
        assert_eq!(previous_month("2024-01"), Some("2023-12".to_string()));
    }

    #[test]
    fn test_previous_month_invalid_input() {
        assert_eq!(previous_month("invalid"), None);
    }

    #[test]
    fn test_previous_month_basic() {
        assert_eq!(previous_month("2024-03"), Some("2024-02".to_string()));
    }

    #[test]
    fn test_previous_month_year_boundary() {
        assert_eq!(previous_month("2024-01"), Some("2023-12".to_string()));
    }

    #[test]
    fn test_previous_month_invalid_format() {
        assert_eq!(previous_month("invalid"), None);
    }

    #[test]
    fn test_parse_month_valid() {
        assert_eq!(parse_month("2024-03"), Some((2024, 3)));
    }

    #[test]
    fn test_parse_month_single_digit_month() {
        assert_eq!(parse_month("2024-3"), Some((2024, 3)));
    }

    #[test]
    fn test_parse_month_invalid_format() {
        assert_eq!(parse_month("202403"), None);
    }

    #[test]
    fn test_parse_month_empty() {
        assert_eq!(parse_month(""), None);
    }

    #[test]
    fn test_is_future_month_true() {
        assert!(is_future_month("2024-04", "2024-03"));
    }

    #[test]
    fn test_is_future_month_same() {
        assert!(!is_future_month("2024-03", "2024-03"));
    }

    #[test]
    fn test_is_future_month_past() {
        assert!(!is_future_month("2024-02", "2024-03"));
    }

    #[test]
    fn test_is_future_month_different_year() {
        assert!(is_future_month("2025-01", "2024-12"));
    }

    #[test]
    fn test_months_between_same_month() {
        assert_eq!(months_between("2024-03", "2024-03"), 0);
    }

    #[test]
    fn test_months_between_one_month() {
        assert_eq!(months_between("2024-03", "2024-04"), 1);
    }

    #[test]
    fn test_months_between_cross_year() {
        assert_eq!(months_between("2024-11", "2025-02"), 3);
    }

    #[test]
    fn test_months_between_negative() {
        assert_eq!(months_between("2024-06", "2024-03"), -3);
    }

    #[test]
    fn test_months_between_full_year() {
        assert_eq!(months_between("2023-01", "2024-01"), 12);
    }

    #[test]
    fn test_months_between_invalid_from() {
        assert_eq!(months_between("invalid", "2024-03"), 0);
    }

    #[test]
    fn test_months_between_invalid_to() {
        assert_eq!(months_between("2024-03", "invalid"), 0);
    }

    #[test]
    fn test_generate_future_months_basic() {
        let months = generate_future_months("2024-10", 3);
        assert_eq!(months, vec!["2024-11", "2024-12", "2025-01"]);
    }

    #[test]
    fn test_generate_future_months_cross_year() {
        let months = generate_future_months("2024-12", 2);
        assert_eq!(months, vec!["2025-01", "2025-02"]);
    }

    #[test]
    fn test_generate_future_months_invalid() {
        let months = generate_future_months("invalid", 3);
        assert!(months.is_empty());
    }

    #[test]
    fn test_generate_future_months_zero() {
        let months = generate_future_months("2024-03", 0);
        assert!(months.is_empty());
    }
}
