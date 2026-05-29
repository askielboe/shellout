use rust_decimal::Decimal;
use unicode_width::UnicodeWidthStr;

use crate::models::Transaction;

// Re-export from shellout-core
pub use shellout_core::models::CategoryStats;
#[allow(unused_imports)]
pub use shellout_core::stats::{
    calculate_average, calculate_category_stats, calculate_header_stats, last_n_average,
};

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
    if amount < Decimal::ZERO {
        Style::new().fg(Color::Red)
    } else if amount > Decimal::ZERO {
        Style::new().fg(Color::Green)
    } else {
        Style::new()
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
mod tests;
