use std::collections::HashMap;

use rust_decimal::Decimal;

use crate::models::Transaction;

pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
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

pub fn calculate_category_stats(transactions: &[Transaction], category: &str, archived: &[String]) -> CategoryStats {
    let mut monthly_data: HashMap<String, (Decimal, Decimal)> = HashMap::new();

    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        if t.display_category() != category {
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

    CategoryStats {
        avg_all_time: calculate_average(&all_spending),
        avg_12_months: last_n_average(&all_spending, 12),
        avg_6_months: last_n_average(&all_spending, 6),
        avg_3_months: last_n_average(&all_spending, 3),
        monthly_data: monthly_spending,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
