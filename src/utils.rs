use std::collections::HashMap;

use rust_decimal::Decimal;
use unicode_width::UnicodeWidthStr;

use crate::models::Transaction;

pub fn is_valid_month(s: &str) -> bool {
    if s.len() < 7 {
        return false;
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' {
        return false;
    }
    let year: Option<i32> = s[0..4].parse().ok();
    let month: Option<u32> = s[5..7].parse().ok();
    match (year, month) {
        (Some(y), Some(m)) => (1900..=9999).contains(&y) && (1..=12).contains(&m),
        _ => false,
    }
}

pub fn truncate(s: &str, max: usize) -> String {
    if s.width() <= max {
        s.to_string()
    } else {
        let mut result = String::new();
        let mut width = 0;
        for c in s.chars() {
            let char_width = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
            if width + char_width >= max {
                break;
            }
            result.push(c);
            width += char_width;
        }
        format!("{}…", result)
    }
}

pub fn display_width(s: &str) -> usize {
    s.width()
}

pub fn display_width_up_to(s: &str, char_count: usize) -> usize {
    use unicode_width::UnicodeWidthChar;
    s.chars()
        .take(char_count)
        .map(|c| UnicodeWidthChar::width(c).unwrap_or(0))
        .sum()
}

pub fn pad_to_width(s: &str, width: usize) -> String {
    let current_width = s.width();
    if current_width >= width {
        s.to_string()
    } else {
        format!("{}{}", s, " ".repeat(width - current_width))
    }
}

pub fn calculate_average(values: &[Decimal]) -> Decimal {
    if values.is_empty() {
        Decimal::ZERO
    } else {
        values.iter().sum::<Decimal>() / Decimal::from(values.len())
    }
}

pub fn last_n_average(values: &[Decimal], n: usize) -> Decimal {
    let last_n: Vec<Decimal> = values.iter().rev().take(n).copied().collect();
    calculate_average(&last_n)
}

pub struct CategoryStats {
    pub avg_all_time: Decimal,
    pub avg_12_months: Decimal,
    pub avg_6_months: Decimal,
    pub avg_3_months: Decimal,
    pub monthly_data: Vec<(String, Decimal, Decimal)>,
}

/// Calculates spending statistics for a single category.
pub fn calculate_category_stats(
    transactions: &[Transaction],
    category: &str,
    archived: &[String],
    budget_start_date: Option<&str>,
) -> CategoryStats {
    calculate_stats_impl(transactions, archived, budget_start_date, |t| {
        t.display_category() == category
    })
}

/// Calculates aggregated statistics for multiple categories (used for header summaries).
pub fn calculate_header_stats(
    transactions: &[Transaction],
    categories: &[String],
    archived: &[String],
    budget_start_date: Option<&str>,
) -> CategoryStats {
    calculate_stats_impl(transactions, archived, budget_start_date, |t| {
        categories.contains(&t.display_category().to_string())
    })
}

fn calculate_stats_impl<F>(
    transactions: &[Transaction],
    archived: &[String],
    budget_start_date: Option<&str>,
    category_filter: F,
) -> CategoryStats
where
    F: Fn(&Transaction) -> bool,
{
    let mut monthly_data: HashMap<String, (Decimal, Decimal)> = HashMap::new();

    for t in transactions {
        if archived.contains(&t.account_name)
            || !t.is_on_or_after(budget_start_date)
            || !category_filter(t)
        {
            continue;
        }
        let month = t.date.get(0..7).unwrap_or("").to_string();
        let (income, spending) = monthly_data
            .entry(month)
            .or_insert((Decimal::ZERO, Decimal::ZERO));
        if t.amount >= Decimal::ZERO {
            *income += t.amount;
        } else {
            *spending += t.amount.abs();
        }
    }

    let mut months: Vec<_> = monthly_data.keys().cloned().collect();
    months.sort();

    let monthly_spending: Vec<(String, Decimal, Decimal)> = months
        .iter()
        .map(|m| {
            let (income, spending) = monthly_data
                .get(m)
                .copied()
                .unwrap_or((Decimal::ZERO, Decimal::ZERO));
            (m.clone(), income, spending)
        })
        .collect();

    let all_spending: Vec<Decimal> = monthly_spending.iter().map(|(_, _, s)| *s).collect();
    let all_income: Vec<Decimal> = monthly_spending.iter().map(|(_, i, _)| *i).collect();

    let total_spending: Decimal = all_spending.iter().sum();
    let total_income: Decimal = all_income.iter().sum();

    let values_for_avg = if total_income > total_spending {
        &all_income
    } else {
        &all_spending
    };

    CategoryStats {
        avg_all_time: calculate_average(values_for_avg),
        avg_12_months: last_n_average(values_for_avg, 12),
        avg_6_months: last_n_average(values_for_avg, 6),
        avg_3_months: last_n_average(values_for_avg, 3),
        monthly_data: monthly_spending,
    }
}

pub struct TransactionDisplayConfig {
    pub show_status: bool,
    pub show_category: bool,
    pub show_account: bool,
    pub date_width: usize,
    pub payee_width: usize,
    pub category_width: usize,
    pub amount_width: usize,
}

impl Default for TransactionDisplayConfig {
    fn default() -> Self {
        Self {
            show_status: true,
            show_category: true,
            show_account: false,
            date_width: 10,
            payee_width: 30,
            category_width: 15,
            amount_width: 10,
        }
    }
}

pub fn transaction_status_icon(t: &Transaction) -> &'static str {
    if t.cleared {
        "✓ "
    } else if t.next_month {
        "→ "
    } else {
        "  "
    }
}

pub fn amount_style(amount: Decimal) -> ratatui::style::Style {
    use ratatui::style::{Color, Style};
    if amount.is_sign_negative() {
        Style::new().fg(Color::Red)
    } else {
        Style::new().fg(Color::Green)
    }
}

pub fn transaction_to_spans(
    t: &Transaction,
    config: &TransactionDisplayConfig,
) -> Vec<ratatui::text::Span<'static>> {
    use ratatui::style::{Color, Style};
    use ratatui::text::Span;

    let mut spans = Vec::new();

    if config.show_status {
        spans.push(Span::styled(
            transaction_status_icon(t).to_string(),
            Style::new().fg(Color::Green),
        ));
    }

    let date = &t.date[..config.date_width.min(t.date.len())];
    spans.push(Span::raw(format!("{} ", date)));

    spans.push(Span::styled(
        format!("{:>width$.2} ", t.amount, width = config.amount_width),
        amount_style(t.amount),
    ));

    spans.push(Span::raw(format!(
        "{:<width$} ",
        truncate(&t.description, config.payee_width),
        width = config.payee_width
    )));

    if config.show_category {
        let cat = t.display_category();
        spans.push(Span::styled(
            format!(
                "{:<width$} ",
                truncate(cat, config.category_width),
                width = config.category_width
            ),
            Style::new().fg(Color::DarkGray),
        ));
    }

    if config.show_account {
        spans.push(Span::styled(
            truncate(&t.account_name, 15),
            Style::new().fg(Color::DarkGray),
        ));
    }

    spans
}

#[cfg(test)]
mod tests {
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
        let transactions = vec![
            tx("2024-01-15", "Transfer", dec!(1000), "Bank"),
            tx("2024-01-20", "Transfer", dec!(-1000), "Bank"),
        ];
        let stats = calculate_category_stats(&transactions, "Transfer", &[], None);
        assert_eq!(stats.avg_all_time, dec!(1000));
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
        assert_eq!(stats.monthly_data[0].2, dec!(150)); // January spending
        assert_eq!(stats.monthly_data[1].2, dec!(180)); // February spending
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
        assert_eq!(stats.monthly_data[0].2, dec!(100));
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
        use ratatui::style::Color;
        let style = amount_style(dec!(0));
        assert_eq!(style.fg, Some(Color::Green));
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
}
