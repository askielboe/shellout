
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
