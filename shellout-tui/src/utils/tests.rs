
use super::*;
use crate::test_utils::TestTransaction;
use rust_decimal_macros::dec;

#[test]
fn test_truncate_short_string() {
    assert_eq!(truncate("hello", 10), "hello");
}

#[test]
fn test_truncate_exact_length() {
    assert_eq!(truncate("hello", 5), "hello");
}

#[test]
fn test_truncate_long_string() {
    assert_eq!(truncate("hello world", 8), "hello w…");
}

#[test]
fn test_truncate_unicode() {
    assert_eq!(truncate("æøåæøå", 4), "æøå…");
}

#[test]
fn test_truncate_empty() {
    assert_eq!(truncate("", 5), "");
}

#[test]
fn test_truncate_wide_chars() {
    assert_eq!(truncate("日本語", 5), "日本…");
}

#[test]
fn test_display_width_ascii() {
    assert_eq!(display_width("hello"), 5);
}

#[test]
fn test_display_width_unicode() {
    assert_eq!(display_width("æøå"), 3);
}

#[test]
fn test_display_width_wide_chars() {
    assert_eq!(display_width("日本語"), 6);
}

#[test]
fn test_pad_to_width_short() {
    assert_eq!(pad_to_width("hi", 5), "hi   ");
}

#[test]
fn test_pad_to_width_exact() {
    assert_eq!(pad_to_width("hello", 5), "hello");
}

#[test]
fn test_pad_to_width_unicode() {
    assert_eq!(pad_to_width("æøå", 5), "æøå  ");
}

#[test]
fn test_pad_to_width_long() {
    assert_eq!(pad_to_width("hello world", 5), "hello world");
}

#[test]
fn test_display_width_up_to_ascii() {
    assert_eq!(display_width_up_to("hello", 3), 3);
    assert_eq!(display_width_up_to("hello", 5), 5);
    assert_eq!(display_width_up_to("hello", 10), 5);
}

#[test]
fn test_display_width_up_to_unicode() {
    assert_eq!(display_width_up_to("æøå", 2), 2);
    assert_eq!(display_width_up_to("æøå", 3), 3);
}

#[test]
fn test_display_width_up_to_wide_chars() {
    assert_eq!(display_width_up_to("日本語", 1), 2);
    assert_eq!(display_width_up_to("日本語", 2), 4);
}

#[test]
fn test_display_width_up_to_mixed() {
    assert_eq!(display_width_up_to("a日b", 1), 1);
    assert_eq!(display_width_up_to("a日b", 2), 3);
    assert_eq!(display_width_up_to("a日b", 3), 4);
}

#[test]
fn test_display_width_up_to_empty() {
    assert_eq!(display_width_up_to("", 5), 0);
    assert_eq!(display_width_up_to("hello", 0), 0);
}

#[test]
fn test_calculate_average_empty() {
    assert_eq!(calculate_average(&[]), Decimal::ZERO);
}

#[test]
fn test_calculate_average_single() {
    assert_eq!(calculate_average(&[dec!(100)]), dec!(100));
}

#[test]
fn test_calculate_average_multiple() {
    assert_eq!(calculate_average(&[dec!(10), dec!(20), dec!(30)]), dec!(20));
}

#[test]
fn test_last_n_average_all() {
    let values = vec![dec!(10), dec!(20), dec!(30)];
    assert_eq!(last_n_average(&values, 10), dec!(20));
}

#[test]
fn test_last_n_average_partial() {
    let values = vec![dec!(10), dec!(20), dec!(30), dec!(40)];
    assert_eq!(last_n_average(&values, 2), dec!(35));
}

#[test]
fn test_last_n_average_empty() {
    assert_eq!(last_n_average(&[], 5), Decimal::ZERO);
}

fn tx(date: &str, category: &str, amount: Decimal, account: &str) -> Transaction {
    TestTransaction::new()
        .id(format!("{}-{}-{}", date, category, amount))
        .date(date)
        .category(category)
        .amount(amount)
        .account(account)
        .build()
}

#[test]
fn test_category_stats_spending_dominant() {
    let transactions = vec![
        tx("2024-01-15", "Groceries", dec!(-100), "Bank"),
        tx("2024-02-15", "Groceries", dec!(-200), "Bank"),
        tx("2024-03-15", "Groceries", dec!(-150), "Bank"),
    ];
    let stats = calculate_category_stats(&transactions, "Groceries", &[], None);
    assert_eq!(stats.avg_all_time, dec!(150));
    assert_eq!(stats.avg_3_months, dec!(150));
}

#[test]
fn test_category_stats_income_dominant() {
    let transactions = vec![
        tx("2024-01-15", "Løn", dec!(30000), "Bank"),
        tx("2024-02-15", "Løn", dec!(30000), "Bank"),
        tx("2024-03-15", "Løn", dec!(33000), "Bank"),
    ];
    let stats = calculate_category_stats(&transactions, "Løn", &[], None);
    assert_eq!(stats.avg_all_time, dec!(31000));
    assert_eq!(stats.avg_3_months, dec!(31000));
}

#[test]
fn test_category_stats_excludes_archived_accounts() {
    let transactions = vec![
        tx("2024-01-15", "Løn", dec!(30000), "Bank"),
        tx("2024-02-15", "Løn", dec!(30000), "Archived"),
    ];
    let archived = vec!["Archived".to_string()];
    let stats = calculate_category_stats(&transactions, "Løn", &archived, None);
    assert_eq!(stats.avg_all_time, dec!(30000));
    assert_eq!(stats.monthly_data.len(), 1);
}

#[test]
fn test_category_stats_empty_transactions() {
    let stats = calculate_category_stats(&[], "Groceries", &[], None);
    assert_eq!(stats.avg_all_time, Decimal::ZERO);
    assert_eq!(stats.avg_12_months, Decimal::ZERO);
    assert_eq!(stats.monthly_data.len(), 0);
}

#[test]
fn test_category_stats_equal_income_and_spending() {
    // When inflow and outflow are equal, the net activity is 0
    let transactions = vec![
        tx("2024-01-15", "Transfer", dec!(1000), "Bank"),
        tx("2024-01-20", "Transfer", dec!(-1000), "Bank"),
    ];
    let stats = calculate_category_stats(&transactions, "Transfer", &[], None);
    assert_eq!(stats.avg_all_time, Decimal::ZERO);
}

#[test]
fn test_category_stats_filters_by_budget_start_date() {
    let transactions = vec![
        tx("2024-01-15", "Groceries", dec!(-500), "Bank"),
        tx("2024-06-15", "Groceries", dec!(-200), "Bank"),
        tx("2025-01-15", "Groceries", dec!(-100), "Bank"),
    ];
    let stats = calculate_category_stats(&transactions, "Groceries", &[], Some("2025-01-01"));
    assert_eq!(stats.monthly_data.len(), 1);
    assert_eq!(stats.avg_all_time, dec!(100));
}

#[test]
fn test_category_stats_includes_all_without_start_date() {
    let transactions = vec![
        tx("2024-01-15", "Groceries", dec!(-300), "Bank"),
        tx("2024-02-15", "Groceries", dec!(-300), "Bank"),
        tx("2024-03-15", "Groceries", dec!(-300), "Bank"),
    ];
    let stats = calculate_category_stats(&transactions, "Groceries", &[], None);
    assert_eq!(stats.monthly_data.len(), 3);
    assert_eq!(stats.avg_all_time, dec!(300));
}

#[test]
fn test_header_stats_aggregates_multiple_categories() {
    let transactions = vec![
        tx("2024-01-15", "Groceries", dec!(-100), "Bank"),
        tx("2024-01-20", "Restaurants", dec!(-50), "Bank"),
        tx("2024-02-15", "Groceries", dec!(-120), "Bank"),
        tx("2024-02-20", "Restaurants", dec!(-60), "Bank"),
    ];
    let categories = vec!["Groceries".to_string(), "Restaurants".to_string()];
    let stats = calculate_header_stats(&transactions, &categories, &[], None);
    assert_eq!(stats.monthly_data.len(), 2);
    // January: 100 + 50 = 150, February: 120 + 60 = 180
    assert_eq!(stats.monthly_data[0].spending, dec!(150)); // January spending
    assert_eq!(stats.monthly_data[1].spending, dec!(180)); // February spending
}

#[test]
fn test_header_stats_excludes_other_categories() {
    let transactions = vec![
        tx("2024-01-15", "Groceries", dec!(-100), "Bank"),
        tx("2024-01-20", "Transport", dec!(-50), "Bank"), // Not in categories list
    ];
    let categories = vec!["Groceries".to_string()];
    let stats = calculate_header_stats(&transactions, &categories, &[], None);
    assert_eq!(stats.monthly_data.len(), 1);
    assert_eq!(stats.monthly_data[0].spending, dec!(100));
}

#[test]
fn test_header_stats_empty_categories() {
    let transactions = vec![tx("2024-01-15", "Groceries", dec!(-100), "Bank")];
    let categories: Vec<String> = vec![];
    let stats = calculate_header_stats(&transactions, &categories, &[], None);
    assert!(stats.monthly_data.is_empty());
    assert_eq!(stats.avg_all_time, Decimal::ZERO);
}

#[test]
fn test_transaction_status_icon_cleared() {
    let t = TestTransaction::new().cleared(true).build();
    assert_eq!(transaction_status_icon(&t), "✓ ");
}

#[test]
fn test_transaction_status_icon_next_month() {
    let t = TestTransaction::new().next_month(true).build();
    assert_eq!(transaction_status_icon(&t), "→ ");
}

#[test]
fn test_transaction_status_icon_default() {
    let t = TestTransaction::new().build();
    assert_eq!(transaction_status_icon(&t), "  ");
}

#[test]
fn test_amount_style_negative() {
    use ratatui::style::Color;
    let style = amount_style(dec!(-50));
    assert_eq!(style.fg, Some(Color::Red));
}

#[test]
fn test_amount_style_positive() {
    use ratatui::style::Color;
    let style = amount_style(dec!(50));
    assert_eq!(style.fg, Some(Color::Green));
}

#[test]
fn test_amount_style_zero() {
    let style = amount_style(dec!(0));
    assert_eq!(style.fg, None);
}

#[test]
fn test_amount_style_negative_zero() {
    let style = amount_style(dec!(-0));
    assert_eq!(style.fg, None);
}

#[test]
fn test_transaction_display_config_default() {
    let config = TransactionDisplayConfig::default();
    assert!(config.show_status);
    assert!(config.show_category);
    assert!(!config.show_account);
    assert_eq!(config.date_width, 10);
    assert_eq!(config.payee_width, 30);
    assert_eq!(config.category_width, 15);
    assert_eq!(config.amount_width, 10);
}

#[test]
fn test_transaction_to_spans_basic() {
    let t = TestTransaction::new()
        .date("2024-01-15")
        .description("Test Payee")
        .amount(dec!(-50))
        .category("Groceries")
        .build();
    let config = TransactionDisplayConfig::default();
    let spans = transaction_to_spans(&t, &config);
    assert_eq!(spans.len(), 5);
}

#[test]
fn test_transaction_to_spans_with_account() {
    let t = TestTransaction::new()
        .date("2024-01-15")
        .description("Test Payee")
        .amount(dec!(-50))
        .category("Groceries")
        .account("Checking")
        .build();
    let config = TransactionDisplayConfig {
        show_account: true,
        ..Default::default()
    };
    let spans = transaction_to_spans(&t, &config);
    assert_eq!(spans.len(), 6);
}

#[test]
fn test_transaction_to_spans_without_status() {
    let t = TestTransaction::new()
        .date("2024-01-15")
        .description("Test Payee")
        .amount(dec!(-50))
        .category("Groceries")
        .build();
    let config = TransactionDisplayConfig {
        show_status: false,
        ..Default::default()
    };
    let spans = transaction_to_spans(&t, &config);
    assert_eq!(spans.len(), 4);
}

#[test]
fn test_transaction_to_spans_without_category() {
    let t = TestTransaction::new()
        .date("2024-01-15")
        .description("Test Payee")
        .amount(dec!(-50))
        .category("Groceries")
        .build();
    let config = TransactionDisplayConfig {
        show_category: false,
        ..Default::default()
    };
    let spans = transaction_to_spans(&t, &config);
    assert_eq!(spans.len(), 4);
}

#[test]
fn test_transaction_to_spans_matcher_config() {
    let t = TestTransaction::new()
        .date("2024-01-15")
        .description("Test Payee")
        .amount(dec!(-50))
        .category("Groceries")
        .account("Checking")
        .build();
    let config = TransactionDisplayConfig {
        show_status: false,
        show_category: false,
        show_account: true,
        payee_width: 35,
        ..Default::default()
    };
    let spans = transaction_to_spans(&t, &config);
    assert_eq!(spans.len(), 4);
}

#[test]
fn test_transaction_to_spans_short_date() {
    let t = TestTransaction::new()
        .date("2024")
        .description("Test")
        .amount(dec!(-50))
        .build();
    let config = TransactionDisplayConfig::default();
    let spans = transaction_to_spans(&t, &config);
    assert_eq!(spans.len(), 5);
}

#[test]
fn test_transaction_to_spans_empty_date() {
    let t = TestTransaction::new()
        .date("")
        .description("Test")
        .amount(dec!(-50))
        .build();
    let config = TransactionDisplayConfig::default();
    let spans = transaction_to_spans(&t, &config);
    assert_eq!(spans.len(), 5);
}

#[test]
fn test_transaction_to_spans_amount_colors() {
    use ratatui::style::Color;

    let negative = TestTransaction::new().amount(dec!(-100)).build();
    let positive = TestTransaction::new().amount(dec!(100)).build();
    let config = TransactionDisplayConfig {
        show_status: false,
        show_category: false,
        ..Default::default()
    };

    let neg_spans = transaction_to_spans(&negative, &config);
    let pos_spans = transaction_to_spans(&positive, &config);

    assert_eq!(neg_spans[1].style.fg, Some(Color::Red));
    assert_eq!(pos_spans[1].style.fg, Some(Color::Green));
}

#[test]
fn test_valid_month_formats() {
    assert!(is_valid_month("2025-01"));
    assert!(is_valid_month("2025-12"));
    assert!(is_valid_month("1999-06"));
    assert!(is_valid_month("2025-01-15"));
}

#[test]
fn test_invalid_month_formats() {
    assert!(!is_valid_month("2025-00"));
    assert!(!is_valid_month("2025-13"));
    assert!(!is_valid_month("2025-99"));
    assert!(!is_valid_month("202512"));
    assert!(!is_valid_month("25-12"));
    assert!(!is_valid_month(""));
    assert!(!is_valid_month("abcd-ef"));
}
