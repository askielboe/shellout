use unicode_width::UnicodeWidthStr;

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

#[cfg(test)]
mod tests;
