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
mod tests;
