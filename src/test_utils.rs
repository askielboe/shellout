#[cfg(test)]
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

#[cfg(test)]
use std::path::PathBuf;

#[cfg(test)]
use crate::state::AppState;

#[cfg(test)]
pub fn key(code: KeyCode) -> KeyEvent {
    KeyEvent {
        code,
        modifiers: KeyModifiers::empty(),
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    }
}

#[cfg(test)]
pub fn test_state() -> AppState {
    AppState::new(
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        PathBuf::new(),
    )
}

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
        (Some(y), Some(m)) => y >= 1900 && y <= 9999 && m >= 1 && m <= 12,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_month_formats() {
        assert!(is_valid_month("2025-01"));
        assert!(is_valid_month("2025-12"));
        assert!(is_valid_month("1999-06"));
        assert!(is_valid_month("2025-01-15")); // extra chars ok
    }

    #[test]
    fn test_invalid_month_formats() {
        assert!(!is_valid_month("2025-00")); // month 0
        assert!(!is_valid_month("2025-13")); // month 13
        assert!(!is_valid_month("2025-99")); // month 99
        assert!(!is_valid_month("202512")); // no dash
        assert!(!is_valid_month("25-12")); // short year
        assert!(!is_valid_month("")); // empty
        assert!(!is_valid_month("abcd-ef")); // not numbers
    }
}
