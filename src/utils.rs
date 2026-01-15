use std::collections::HashMap;

use rust_decimal::Decimal;
use unicode_width::UnicodeWidthStr;

use crate::models::Transaction;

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

pub fn calculate_category_stats(transactions: &[Transaction], category: &str, archived: &[String], budget_start_date: Option<&str>) -> CategoryStats {
    let mut monthly_data: HashMap<String, (Decimal, Decimal)> = HashMap::new();

    for t in transactions {
        if archived.contains(&t.account_name) || !t.is_on_or_after(budget_start_date) || t.display_category() != category {
            continue;
        }
        let month = t.date.get(0..7).unwrap_or("").to_string();
        let (income, spending) = monthly_data.entry(month).or_insert((Decimal::ZERO, Decimal::ZERO));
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
            let (income, spending) = monthly_data.get(m).copied().unwrap_or((Decimal::ZERO, Decimal::ZERO));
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
}
