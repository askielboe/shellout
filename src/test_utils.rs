#[cfg(test)]
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

#[cfg(test)]
use std::path::PathBuf;

#[cfg(test)]
use crate::state::AppState;

#[cfg(test)]
use crate::models::Transaction;

#[cfg(test)]
use rust_decimal::Decimal;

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

#[cfg(test)]
#[derive(Default)]
pub struct TestTransaction {
    id: Option<String>,
    account: Option<String>,
    date: Option<String>,
    description: Option<String>,
    category: Option<String>,
    user_category: Option<String>,
    amount: Option<Decimal>,
    balance: Option<Decimal>,
    currency: Option<String>,
    cleared: Option<bool>,
    reconciled: Option<bool>,
    next_month: Option<bool>,
}

#[cfg(test)]
impl TestTransaction {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn account(mut self, account: impl Into<String>) -> Self {
        self.account = Some(account.into());
        self
    }

    pub fn date(mut self, date: impl Into<String>) -> Self {
        self.date = Some(date.into());
        self
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }

    pub fn user_category(mut self, user_category: impl Into<String>) -> Self {
        self.user_category = Some(user_category.into());
        self
    }

    pub fn amount(mut self, amount: Decimal) -> Self {
        self.amount = Some(amount);
        self
    }

    pub fn balance(mut self, balance: Decimal) -> Self {
        self.balance = Some(balance);
        self
    }

    pub fn currency(mut self, currency: impl Into<String>) -> Self {
        self.currency = Some(currency.into());
        self
    }

    pub fn cleared(mut self, cleared: bool) -> Self {
        self.cleared = Some(cleared);
        self
    }

    pub fn reconciled(mut self, reconciled: bool) -> Self {
        self.reconciled = Some(reconciled);
        self
    }

    pub fn next_month(mut self, next_month: bool) -> Self {
        self.next_month = Some(next_month);
        self
    }

    pub fn build(self) -> Transaction {
        Transaction {
            id: self.id.unwrap_or_else(|| "test-id".to_string()),
            account_name: self.account.unwrap_or_else(|| "Test".to_string()),
            date: self.date.unwrap_or_else(|| "2025-01-15".to_string()),
            description: self.description.unwrap_or_else(|| "Test".to_string()),
            category_name: self.category.unwrap_or_default(),
            user_category: self.user_category,
            amount: self.amount.unwrap_or(Decimal::ZERO),
            balance: self.balance.unwrap_or(Decimal::ZERO),
            currency: self.currency.unwrap_or_else(|| "DKK".to_string()),
            cleared: self.cleared.unwrap_or(false),
            reconciled: self.reconciled.unwrap_or(false),
            next_month: self.next_month.unwrap_or(false),
        }
    }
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
        (Some(y), Some(m)) => (1900..=9999).contains(&y) && (1..=12).contains(&m),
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
