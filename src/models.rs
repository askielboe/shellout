use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};

fn deserialize_nullable_decimal<'de, D>(deserializer: D) -> Result<Decimal, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<Decimal>::deserialize(deserializer).map(|opt| opt.unwrap_or(Decimal::ZERO))
}

/// Raw transaction data as imported from JSON files.
///
/// Fields use PascalCase to match the import format. Optional fields
/// default to sensible values during conversion to [`Transaction`].

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct JsonTransaction {
    pub id: Option<String>,
    pub account_name: Option<String>,
    pub date: String,
    pub description: Option<String>,
    pub category_name: Option<String>,
    #[serde(deserialize_with = "deserialize_nullable_decimal")]
    pub amount: Decimal,
    #[serde(deserialize_with = "deserialize_nullable_decimal")]
    pub balance: Decimal,
    pub currency: Option<String>,
}

/// A financial transaction record.
///
/// Represents a single transaction with its metadata, categorization,
/// and approval status. The `user_category` field stores manual overrides
/// while `category_name` preserves the original imported category.

#[derive(Clone)]
pub struct Transaction {
    pub id: String,
    pub account_name: String,
    pub date: String,
    pub description: String,
    pub category_name: String,
    pub user_category: Option<String>,
    pub amount: Decimal,
    pub balance: Decimal,
    pub currency: String,
    pub cleared: bool,
    pub next_month: bool,
}

/// A bank account with its current balance.
#[derive(Clone)]
pub struct Account {
    pub name: String,
    pub balance: Decimal,
    pub currency: String,
}

/// Defines how often a scheduled transaction repeats.
///
/// `Monthly(day)` specifies the day of month (1-31), while `MonthlyLast`
/// always schedules on the last day of each month.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Recurrence {
    Once,
    Weekly,
    Biweekly,
    Monthly(u8),
    MonthlyLast,
    Bimonthly,
    Quarterly,
    Semiannual,
    Yearly,
}

impl Recurrence {
    /// Converts to database string representation.
    pub fn to_db_string(self) -> String {
        match self {
            Recurrence::Once => "once".into(),
            Recurrence::Weekly => "weekly".into(),
            Recurrence::Biweekly => "biweekly".into(),
            Recurrence::Monthly(day) => format!("monthly_{}", day),
            Recurrence::MonthlyLast => "monthly_last".into(),
            Recurrence::Bimonthly => "bimonthly".into(),
            Recurrence::Quarterly => "quarterly".into(),
            Recurrence::Semiannual => "semiannual".into(),
            Recurrence::Yearly => "yearly".into(),
        }
    }

    /// Parses from database string representation.
    pub fn from_db_string(s: &str) -> Option<Self> {
        match s {
            "once" => Some(Recurrence::Once),
            "weekly" => Some(Recurrence::Weekly),
            "biweekly" => Some(Recurrence::Biweekly),
            "monthly_last" => Some(Recurrence::MonthlyLast),
            "bimonthly" => Some(Recurrence::Bimonthly),
            "quarterly" => Some(Recurrence::Quarterly),
            "semiannual" => Some(Recurrence::Semiannual),
            "yearly" => Some(Recurrence::Yearly),
            s if s.starts_with("monthly_") => s
                .strip_prefix("monthly_")?
                .parse::<u8>()
                .ok()
                .map(Recurrence::Monthly),
            _ => None,
        }
    }

    /// Returns a human-readable description.
    pub fn display(&self) -> String {
        match self {
            Recurrence::Once => "Once".into(),
            Recurrence::Weekly => "Weekly".into(),
            Recurrence::Biweekly => "Every 2 weeks".into(),
            Recurrence::Monthly(_) => "Monthly".into(),
            Recurrence::MonthlyLast => "Monthly (last)".into(),
            Recurrence::Bimonthly => "Every 2 months".into(),
            Recurrence::Quarterly => "Every 3 months".into(),
            Recurrence::Semiannual => "Every 6 months".into(),
            Recurrence::Yearly => "Yearly".into(),
        }
    }

    /// Calculates the next occurrence date after the given date.
    ///
    /// Returns `None` for `Once` recurrence.
    pub fn calculate_next_date(&self, current_date: &str) -> Option<String> {
        use chrono::{Datelike, NaiveDate};

        let date = NaiveDate::parse_from_str(current_date, "%Y-%m-%d").ok()?;

        match self {
            Recurrence::Once => None,
            Recurrence::Weekly => {
                let next = date + chrono::Duration::days(7);
                Some(next.format("%Y-%m-%d").to_string())
            }
            Recurrence::Biweekly => {
                let next = date + chrono::Duration::days(14);
                Some(next.format("%Y-%m-%d").to_string())
            }
            Recurrence::Monthly(day) => {
                let (mut year, mut month) = (date.year(), date.month());
                month += 1;
                if month > 12 {
                    month = 1;
                    year += 1;
                }
                let days_in_month = days_in_month(year, month);
                let actual_day = (*day as u32).min(days_in_month);
                Some(
                    NaiveDate::from_ymd_opt(year, month, actual_day)?
                        .format("%Y-%m-%d")
                        .to_string(),
                )
            }
            Recurrence::MonthlyLast => {
                let (mut year, mut month) = (date.year(), date.month());
                month += 1;
                if month > 12 {
                    month = 1;
                    year += 1;
                }
                let last_day = days_in_month(year, month);
                Some(
                    NaiveDate::from_ymd_opt(year, month, last_day)?
                        .format("%Y-%m-%d")
                        .to_string(),
                )
            }
            Recurrence::Bimonthly => add_months(&date, 2),
            Recurrence::Quarterly => add_months(&date, 3),
            Recurrence::Semiannual => add_months(&date, 6),
            Recurrence::Yearly => add_months(&date, 12),
        }
    }

    /// Calculates the previous occurrence date before the given date.
    ///
    /// Returns `None` for `Once` recurrence.
    pub fn calculate_previous_date(&self, current_date: &str) -> Option<String> {
        use chrono::{Datelike, NaiveDate};

        let date = NaiveDate::parse_from_str(current_date, "%Y-%m-%d").ok()?;

        match self {
            Recurrence::Once => None,
            Recurrence::Weekly => {
                let prev = date - chrono::Duration::days(7);
                Some(prev.format("%Y-%m-%d").to_string())
            }
            Recurrence::Biweekly => {
                let prev = date - chrono::Duration::days(14);
                Some(prev.format("%Y-%m-%d").to_string())
            }
            Recurrence::Monthly(day) => {
                let (mut year, mut month) = (date.year(), date.month());
                if month <= 1 {
                    month = 12;
                    year -= 1;
                } else {
                    month -= 1;
                }
                let days_in_prev = days_in_month(year, month);
                let actual_day = (*day as u32).min(days_in_prev);
                Some(
                    NaiveDate::from_ymd_opt(year, month, actual_day)?
                        .format("%Y-%m-%d")
                        .to_string(),
                )
            }
            Recurrence::MonthlyLast => {
                let (mut year, mut month) = (date.year(), date.month());
                if month <= 1 {
                    month = 12;
                    year -= 1;
                } else {
                    month -= 1;
                }
                let last_day = days_in_month(year, month);
                Some(
                    NaiveDate::from_ymd_opt(year, month, last_day)?
                        .format("%Y-%m-%d")
                        .to_string(),
                )
            }
            Recurrence::Bimonthly => subtract_months(&date, 2),
            Recurrence::Quarterly => subtract_months(&date, 3),
            Recurrence::Semiannual => subtract_months(&date, 6),
            Recurrence::Yearly => subtract_months(&date, 12),
        }
    }

    /// Returns all available recurrence options for UI selection.
    pub fn all_options() -> Vec<Recurrence> {
        vec![
            Recurrence::Once,
            Recurrence::Weekly,
            Recurrence::Biweekly,
            Recurrence::Monthly(1),
            Recurrence::MonthlyLast,
            Recurrence::Bimonthly,
            Recurrence::Quarterly,
            Recurrence::Semiannual,
            Recurrence::Yearly,
        ]
    }

    /// Returns average monthly frequency for budget calculations.
    pub fn occurrences_per_month(&self) -> rust_decimal::Decimal {
        use rust_decimal::Decimal;
        use rust_decimal_macros::dec;

        match self {
            Recurrence::Once => dec!(0),
            Recurrence::Weekly => Decimal::from(52) / Decimal::from(12),
            Recurrence::Biweekly => Decimal::from(26) / Decimal::from(12),
            Recurrence::Monthly(_) | Recurrence::MonthlyLast => dec!(1),
            Recurrence::Bimonthly => Decimal::from(1) / Decimal::from(2),
            Recurrence::Quarterly => Decimal::from(1) / Decimal::from(3),
            Recurrence::Semiannual => Decimal::from(1) / Decimal::from(6),
            Recurrence::Yearly => Decimal::from(1) / Decimal::from(12),
        }
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    use chrono::{Datelike, NaiveDate};
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(30)
}

fn add_months(date: &chrono::NaiveDate, months: u32) -> Option<String> {
    use chrono::{Datelike, NaiveDate};

    let total_months = date.month0() + months;
    let year = date.year() + (total_months / 12) as i32;
    let month = (total_months % 12) + 1;
    let days_in_target = days_in_month(year, month);
    let day = date.day().min(days_in_target);
    Some(
        NaiveDate::from_ymd_opt(year, month, day)?
            .format("%Y-%m-%d")
            .to_string(),
    )
}

fn subtract_months(date: &chrono::NaiveDate, months: u32) -> Option<String> {
    use chrono::{Datelike, NaiveDate};

    let total_months = date.year() * 12 + date.month0() as i32 - months as i32;
    if total_months < 0 {
        return None;
    }
    let year = total_months / 12;
    let month = (total_months % 12) as u32 + 1;
    let days_in_target = days_in_month(year, month);
    let day = date.day().min(days_in_target);
    Some(
        NaiveDate::from_ymd_opt(year, month, day)?
            .format("%Y-%m-%d")
            .to_string(),
    )
}

/// A recurring or one-time scheduled transaction.
///
/// Used for budgeting obligations and matching against actual transactions.

#[derive(Clone)]
pub struct ScheduledTransaction {
    pub id: String,
    pub description: String,
    pub category: String,
    pub amount: Decimal,
    pub currency: String,
    pub recurrence: Recurrence,
    pub next_date: String,
    pub created_at: String,
}

/// A savings target for a budget category.
///
/// Tracks progress toward a goal amount by a target date.
/// Can be one-time (default) or recurring (monthly, quarterly, etc.).

#[derive(Clone)]
pub struct CategoryTarget {
    pub id: String,
    pub category_name: String,
    pub target_amount: Decimal,
    /// Target date in YYYY-MM format. Required for one-time targets,
    /// optional for recurring targets (acts as end date if set).
    pub target_date: String,
    pub saved_amount: Decimal,
    pub created_at: String,
    /// Recurrence pattern for recurring targets. None means one-time target.
    pub recurrence: Option<Recurrence>,
}

impl Recurrence {
    /// Returns recurrence options suitable for budget targets.
    /// Excludes Weekly/Biweekly since they don't align with monthly budget cycles.
    pub fn target_options() -> Vec<Recurrence> {
        vec![
            Recurrence::Monthly(1),
            Recurrence::Bimonthly,
            Recurrence::Quarterly,
            Recurrence::Semiannual,
            Recurrence::Yearly,
        ]
    }
}

impl Transaction {
    /// Returns the effective category, preferring user override if set.
    pub fn display_category(&self) -> &str {
        self.user_category.as_deref().unwrap_or(&self.category_name)
    }

    /// Returns the month (YYYY-MM) this transaction counts toward.
    ///
    /// If `next_month` is set, returns the following month.
    pub fn effective_month(&self) -> String {
        let base_month = self.date.get(0..7).unwrap_or("").to_string();
        if self.next_month {
            let parts: Vec<&str> = base_month.split('-').collect();
            if parts.len() >= 2
                && let (Some(year), Some(month)) =
                    (parts[0].parse::<i32>().ok(), parts[1].parse::<u32>().ok())
            {
                let (new_year, new_month) = if month >= 12 {
                    (year + 1, 1)
                } else {
                    (year, month + 1)
                };
                return format!("{}-{:02}", new_year, new_month);
            }
            base_month
        } else {
            base_month
        }
    }

    /// Returns true if this transaction is on or after the budget start date.
    ///
    /// For `next_month` transactions, compares the effective month instead.
    pub fn is_on_or_after(&self, budget_start_date: Option<&str>) -> bool {
        budget_start_date.is_none_or(|start| {
            if self.next_month {
                let start_month = start.get(0..7).unwrap_or("");
                self.effective_month().as_str() >= start_month
            } else {
                self.date.as_str() >= start
            }
        })
    }
}

impl JsonTransaction {
    /// Converts to a [`Transaction`], generating an ID if missing.
    pub fn into_transaction(self) -> Transaction {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let id = self.id.unwrap_or_else(|| {
            let mut hasher = DefaultHasher::new();
            self.date.hash(&mut hasher);
            self.amount.to_string().hash(&mut hasher);
            self.description.as_deref().unwrap_or("").hash(&mut hasher);
            self.account_name.as_deref().unwrap_or("").hash(&mut hasher);
            format!("gen_{:016x}", hasher.finish())
        });

        Transaction {
            id,
            account_name: self.account_name.unwrap_or_default(),
            date: self.date,
            description: self.description.unwrap_or_default(),
            category_name: self.category_name.unwrap_or_default(),
            user_category: None,
            amount: self.amount,
            balance: self.balance,
            currency: self.currency.unwrap_or_else(|| "DKK".into()),
            cleared: false,
            next_month: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_display_category_prefers_user_category() {
        let transaction = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2025-01-01".into(),
            description: "test".into(),
            category_name: "original".into(),
            user_category: Some("custom".into()),
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: false,
        };
        assert_eq!(transaction.display_category(), "custom");
    }

    #[test]
    fn test_display_category_falls_back_to_category_name() {
        let transaction = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2025-01-01".into(),
            description: "test".into(),
            category_name: "original".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: false,
        };
        assert_eq!(transaction.display_category(), "original");
    }

    #[test]
    fn test_is_on_or_after_none_always_true() {
        let transaction = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2020-01-01".into(),
            description: "test".into(),
            category_name: "cat".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: false,
        };
        assert!(transaction.is_on_or_after(None));
    }

    #[test]
    fn test_is_on_or_after_before_cutoff() {
        let transaction = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2024-12-31".into(),
            description: "test".into(),
            category_name: "cat".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: false,
        };
        assert!(!transaction.is_on_or_after(Some("2025-01-01")));
    }

    #[test]
    fn test_is_on_or_after_on_cutoff() {
        let transaction = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2025-01-01".into(),
            description: "test".into(),
            category_name: "cat".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: false,
        };
        assert!(transaction.is_on_or_after(Some("2025-01-01")));
    }

    #[test]
    fn test_is_on_or_after_after_cutoff() {
        let transaction = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2025-06-15".into(),
            description: "test".into(),
            category_name: "cat".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: false,
        };
        assert!(transaction.is_on_or_after(Some("2025-01-01")));
    }

    #[test]
    fn test_is_on_or_after_next_month_before_cutoff() {
        let transaction = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2024-12-31".into(),
            description: "test".into(),
            category_name: "cat".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: true,
        };
        assert!(transaction.is_on_or_after(Some("2025-01-01")));
    }

    #[test]
    fn test_is_on_or_after_next_month_still_before_cutoff() {
        let transaction = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2024-11-30".into(),
            description: "test".into(),
            category_name: "cat".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: true,
        };
        assert!(!transaction.is_on_or_after(Some("2025-01-01")));
    }

    #[test]
    fn test_json_transaction_conversion_with_id() {
        let json_tx = JsonTransaction {
            id: Some("custom_id".into()),
            account_name: Some("Checking".into()),
            date: "2025-01-01T00:00:00".into(),
            description: Some("Coffee".into()),
            category_name: Some("Food".into()),
            amount: dec!(-5),
            balance: dec!(100),
            currency: Some("USD".into()),
        };

        let tx = json_tx.into_transaction();
        assert_eq!(tx.id, "custom_id");
        assert_eq!(tx.account_name, "Checking");
        assert_eq!(tx.description, "Coffee");
        assert_eq!(tx.currency, "USD");
    }

    #[test]
    fn test_json_transaction_generates_id_when_missing() {
        let json_tx = JsonTransaction {
            id: None,
            account_name: Some("Checking".into()),
            date: "2025-01-01".into(),
            description: Some("Coffee".into()),
            category_name: Some("Food".into()),
            amount: dec!(-5),
            balance: dec!(100),
            currency: Some("USD".into()),
        };

        let tx = json_tx.into_transaction();
        assert!(tx.id.starts_with("gen_"));
        assert_eq!(tx.id.len(), 20);
    }

    #[test]
    fn test_json_transaction_defaults_currency_to_dkk() {
        let json_tx = JsonTransaction {
            id: Some("1".into()),
            account_name: Some("test".into()),
            date: "2025-01-01".into(),
            description: Some("test".into()),
            category_name: Some("test".into()),
            amount: Decimal::ZERO,
            balance: Decimal::ZERO,
            currency: None,
        };

        let tx = json_tx.into_transaction();
        assert_eq!(tx.currency, "DKK");
    }

    #[test]
    fn test_json_transaction_handles_missing_fields() {
        let json_tx = JsonTransaction {
            id: None,
            account_name: None,
            date: "2025-01-01".into(),
            description: None,
            category_name: None,
            amount: Decimal::ZERO,
            balance: Decimal::ZERO,
            currency: None,
        };

        let tx = json_tx.into_transaction();
        assert_eq!(tx.account_name, "");
        assert_eq!(tx.description, "");
        assert_eq!(tx.category_name, "");
        assert_eq!(tx.currency, "DKK");
    }

    #[test]
    fn test_recurrence_once_returns_none() {
        let result = Recurrence::Once.calculate_next_date("2025-01-15");
        assert_eq!(result, None);
    }

    #[test]
    fn test_recurrence_monthly_specific_day() {
        let result = Recurrence::Monthly(15).calculate_next_date("2025-01-15");
        assert_eq!(result, Some("2025-02-15".to_string()));

        let result = Recurrence::Monthly(15).calculate_next_date("2025-12-15");
        assert_eq!(result, Some("2026-01-15".to_string()));
    }

    #[test]
    fn test_recurrence_monthly_handles_short_months() {
        let result = Recurrence::Monthly(31).calculate_next_date("2025-01-31");
        assert_eq!(result, Some("2025-02-28".to_string()));

        let result = Recurrence::Monthly(30).calculate_next_date("2025-01-30");
        assert_eq!(result, Some("2025-02-28".to_string()));
    }

    #[test]
    fn test_recurrence_monthly_last() {
        let result = Recurrence::MonthlyLast.calculate_next_date("2025-01-31");
        assert_eq!(result, Some("2025-02-28".to_string()));

        let result = Recurrence::MonthlyLast.calculate_next_date("2025-02-28");
        assert_eq!(result, Some("2025-03-31".to_string()));
    }

    #[test]
    fn test_recurrence_bimonthly() {
        let result = Recurrence::Bimonthly.calculate_next_date("2025-01-15");
        assert_eq!(result, Some("2025-03-15".to_string()));

        let result = Recurrence::Bimonthly.calculate_next_date("2025-11-15");
        assert_eq!(result, Some("2026-01-15".to_string()));
    }

    #[test]
    fn test_recurrence_quarterly() {
        let result = Recurrence::Quarterly.calculate_next_date("2025-01-15");
        assert_eq!(result, Some("2025-04-15".to_string()));

        let result = Recurrence::Quarterly.calculate_next_date("2025-10-15");
        assert_eq!(result, Some("2026-01-15".to_string()));
    }

    #[test]
    fn test_recurrence_semiannual() {
        let result = Recurrence::Semiannual.calculate_next_date("2025-01-15");
        assert_eq!(result, Some("2025-07-15".to_string()));

        let result = Recurrence::Semiannual.calculate_next_date("2025-07-15");
        assert_eq!(result, Some("2026-01-15".to_string()));
    }

    #[test]
    fn test_recurrence_yearly() {
        let result = Recurrence::Yearly.calculate_next_date("2025-01-15");
        assert_eq!(result, Some("2026-01-15".to_string()));
    }

    #[test]
    fn test_recurrence_weekly() {
        let result = Recurrence::Weekly.calculate_next_date("2025-01-15");
        assert_eq!(result, Some("2025-01-22".to_string()));
    }

    #[test]
    fn test_recurrence_biweekly() {
        let result = Recurrence::Biweekly.calculate_next_date("2025-01-15");
        assert_eq!(result, Some("2025-01-29".to_string()));
    }

    #[test]
    fn test_recurrence_to_db_string() {
        assert_eq!(Recurrence::Once.to_db_string(), "once");
        assert_eq!(Recurrence::Weekly.to_db_string(), "weekly");
        assert_eq!(Recurrence::Biweekly.to_db_string(), "biweekly");
        assert_eq!(Recurrence::Monthly(15).to_db_string(), "monthly_15");
        assert_eq!(Recurrence::MonthlyLast.to_db_string(), "monthly_last");
        assert_eq!(Recurrence::Bimonthly.to_db_string(), "bimonthly");
        assert_eq!(Recurrence::Quarterly.to_db_string(), "quarterly");
        assert_eq!(Recurrence::Semiannual.to_db_string(), "semiannual");
        assert_eq!(Recurrence::Yearly.to_db_string(), "yearly");
    }

    #[test]
    fn test_recurrence_from_db_string() {
        assert_eq!(Recurrence::from_db_string("once"), Some(Recurrence::Once));
        assert_eq!(
            Recurrence::from_db_string("weekly"),
            Some(Recurrence::Weekly)
        );
        assert_eq!(
            Recurrence::from_db_string("biweekly"),
            Some(Recurrence::Biweekly)
        );
        assert_eq!(
            Recurrence::from_db_string("monthly_15"),
            Some(Recurrence::Monthly(15))
        );
        assert_eq!(
            Recurrence::from_db_string("monthly_last"),
            Some(Recurrence::MonthlyLast)
        );
        assert_eq!(
            Recurrence::from_db_string("bimonthly"),
            Some(Recurrence::Bimonthly)
        );
        assert_eq!(
            Recurrence::from_db_string("quarterly"),
            Some(Recurrence::Quarterly)
        );
        assert_eq!(
            Recurrence::from_db_string("semiannual"),
            Some(Recurrence::Semiannual)
        );
        assert_eq!(
            Recurrence::from_db_string("yearly"),
            Some(Recurrence::Yearly)
        );
        assert_eq!(Recurrence::from_db_string("invalid"), None);
    }

    #[test]
    fn test_recurrence_display() {
        assert_eq!(Recurrence::Once.display(), "Once");
        assert_eq!(Recurrence::Weekly.display(), "Weekly");
        assert_eq!(Recurrence::Biweekly.display(), "Every 2 weeks");
        assert_eq!(Recurrence::Monthly(15).display(), "Monthly");
        assert_eq!(Recurrence::MonthlyLast.display(), "Monthly (last)");
        assert_eq!(Recurrence::Bimonthly.display(), "Every 2 months");
        assert_eq!(Recurrence::Quarterly.display(), "Every 3 months");
        assert_eq!(Recurrence::Semiannual.display(), "Every 6 months");
        assert_eq!(Recurrence::Yearly.display(), "Yearly");
    }

    #[test]
    fn test_recurrence_occurrences_per_month() {
        assert_eq!(Recurrence::Once.occurrences_per_month(), dec!(0));
        assert_eq!(
            Recurrence::Weekly.occurrences_per_month(),
            dec!(52) / dec!(12)
        );
        assert_eq!(
            Recurrence::Biweekly.occurrences_per_month(),
            dec!(26) / dec!(12)
        );
        assert_eq!(Recurrence::Monthly(1).occurrences_per_month(), dec!(1));
        assert_eq!(Recurrence::Monthly(15).occurrences_per_month(), dec!(1));
        assert_eq!(Recurrence::MonthlyLast.occurrences_per_month(), dec!(1));
        assert_eq!(
            Recurrence::Bimonthly.occurrences_per_month(),
            dec!(1) / dec!(2)
        );
        assert_eq!(
            Recurrence::Quarterly.occurrences_per_month(),
            dec!(1) / dec!(3)
        );
        assert_eq!(
            Recurrence::Semiannual.occurrences_per_month(),
            dec!(1) / dec!(6)
        );
        assert_eq!(
            Recurrence::Yearly.occurrences_per_month(),
            dec!(1) / dec!(12)
        );
    }

    #[test]
    fn test_decimal_precision_preserved() {
        let a = dec!(0.1);
        let b = dec!(0.2);
        assert_eq!(a + b, dec!(0.3));
    }

    #[test]
    fn test_decimal_large_amounts() {
        let large = dec!(999999999.99);
        let small = dec!(0.01);
        assert_eq!(large + small, dec!(1000000000.00));
    }

    #[test]
    fn test_decimal_small_amounts() {
        let a = dec!(0.01);
        let b = dec!(0.02);
        assert_eq!(a + b, dec!(0.03));
    }

    #[test]
    fn test_decimal_repeated_addition() {
        let mut total = Decimal::ZERO;
        for _ in 0..100 {
            total += dec!(0.01);
        }
        assert_eq!(total, dec!(1.00));
    }

    #[test]
    fn test_previous_date_once_returns_none() {
        let result = Recurrence::Once.calculate_previous_date("2025-01-15");
        assert_eq!(result, None);
    }

    #[test]
    fn test_previous_date_weekly() {
        let result = Recurrence::Weekly.calculate_previous_date("2025-01-22");
        assert_eq!(result, Some("2025-01-15".to_string()));
    }

    #[test]
    fn test_previous_date_biweekly() {
        let result = Recurrence::Biweekly.calculate_previous_date("2025-01-29");
        assert_eq!(result, Some("2025-01-15".to_string()));
    }

    #[test]
    fn test_previous_date_monthly() {
        let result = Recurrence::Monthly(15).calculate_previous_date("2025-02-15");
        assert_eq!(result, Some("2025-01-15".to_string()));

        // Year boundary
        let result = Recurrence::Monthly(15).calculate_previous_date("2025-01-15");
        assert_eq!(result, Some("2024-12-15".to_string()));
    }

    #[test]
    fn test_previous_date_monthly_handles_short_months() {
        // Feb 28 -> Jan 28 (day preserved when going to longer month)
        let result = Recurrence::Monthly(28).calculate_previous_date("2025-02-28");
        assert_eq!(result, Some("2025-01-28".to_string()));

        // For Monthly(31), going back from Mar should give Feb 28
        let result = Recurrence::Monthly(31).calculate_previous_date("2025-03-31");
        assert_eq!(result, Some("2025-02-28".to_string()));
    }

    #[test]
    fn test_previous_date_monthly_last() {
        let result = Recurrence::MonthlyLast.calculate_previous_date("2025-02-28");
        assert_eq!(result, Some("2025-01-31".to_string()));

        let result = Recurrence::MonthlyLast.calculate_previous_date("2025-03-31");
        assert_eq!(result, Some("2025-02-28".to_string()));
    }

    #[test]
    fn test_previous_date_quarterly() {
        let result = Recurrence::Quarterly.calculate_previous_date("2025-04-15");
        assert_eq!(result, Some("2025-01-15".to_string()));

        // Year boundary
        let result = Recurrence::Quarterly.calculate_previous_date("2025-01-15");
        assert_eq!(result, Some("2024-10-15".to_string()));
    }

    #[test]
    fn test_previous_date_semiannual() {
        let result = Recurrence::Semiannual.calculate_previous_date("2025-07-15");
        assert_eq!(result, Some("2025-01-15".to_string()));

        let result = Recurrence::Semiannual.calculate_previous_date("2025-01-15");
        assert_eq!(result, Some("2024-07-15".to_string()));
    }

    #[test]
    fn test_previous_date_yearly() {
        let result = Recurrence::Yearly.calculate_previous_date("2025-01-15");
        assert_eq!(result, Some("2024-01-15".to_string()));
    }

    #[test]
    fn test_previous_date_bimonthly() {
        let result = Recurrence::Bimonthly.calculate_previous_date("2025-03-15");
        assert_eq!(result, Some("2025-01-15".to_string()));

        // Year boundary
        let result = Recurrence::Bimonthly.calculate_previous_date("2025-01-15");
        assert_eq!(result, Some("2024-11-15".to_string()));
    }

    // Tests for days_in_month helper function
    #[test]
    fn test_days_in_month_january() {
        assert_eq!(super::days_in_month(2025, 1), 31);
    }

    #[test]
    fn test_days_in_month_february_non_leap() {
        assert_eq!(super::days_in_month(2025, 2), 28);
    }

    #[test]
    fn test_days_in_month_february_leap() {
        assert_eq!(super::days_in_month(2024, 2), 29);
    }

    #[test]
    fn test_days_in_month_april() {
        assert_eq!(super::days_in_month(2025, 4), 30);
    }

    #[test]
    fn test_days_in_month_december() {
        // December case uses year + 1
        assert_eq!(super::days_in_month(2025, 12), 31);
    }

    #[test]
    fn test_days_in_month_december_leap_year() {
        // December case in a year before leap year
        assert_eq!(super::days_in_month(2023, 12), 31);
    }

    // Tests for subtract_months helper function
    #[test]
    fn test_subtract_months_same_year() {
        use chrono::NaiveDate;
        let date = NaiveDate::from_ymd_opt(2025, 6, 15).unwrap();
        let result = super::subtract_months(&date, 3);
        assert_eq!(result, Some("2025-03-15".to_string()));
    }

    #[test]
    fn test_subtract_months_cross_year() {
        use chrono::NaiveDate;
        let date = NaiveDate::from_ymd_opt(2025, 2, 15).unwrap();
        let result = super::subtract_months(&date, 3);
        assert_eq!(result, Some("2024-11-15".to_string()));
    }

    #[test]
    fn test_subtract_months_clamps_day() {
        use chrono::NaiveDate;
        // March 31 - 1 month = Feb 28
        let date = NaiveDate::from_ymd_opt(2025, 3, 31).unwrap();
        let result = super::subtract_months(&date, 1);
        assert_eq!(result, Some("2025-02-28".to_string()));
    }

    #[test]
    fn test_subtract_months_negative_result() {
        use chrono::NaiveDate;
        // Try to subtract too many months
        let date = NaiveDate::from_ymd_opt(2000, 1, 15).unwrap();
        let result = super::subtract_months(&date, 24001); // More than the total months
        assert_eq!(result, None);
    }

    #[test]
    fn test_subtract_months_to_year_zero() {
        use chrono::NaiveDate;
        let date = NaiveDate::from_ymd_opt(0001, 1, 15).unwrap();
        // Subtracting 1 month would go to year 0, month 12
        let result = super::subtract_months(&date, 1);
        assert_eq!(result, Some("0000-12-15".to_string()));
    }

    // Tests for add_months helper function
    #[test]
    fn test_add_months_same_year() {
        use chrono::NaiveDate;
        let date = NaiveDate::from_ymd_opt(2025, 3, 15).unwrap();
        let result = super::add_months(&date, 3);
        assert_eq!(result, Some("2025-06-15".to_string()));
    }

    #[test]
    fn test_add_months_cross_year() {
        use chrono::NaiveDate;
        let date = NaiveDate::from_ymd_opt(2025, 11, 15).unwrap();
        let result = super::add_months(&date, 3);
        assert_eq!(result, Some("2026-02-15".to_string()));
    }

    #[test]
    fn test_add_months_clamps_day() {
        use chrono::NaiveDate;
        // Jan 31 + 1 month = Feb 28
        let date = NaiveDate::from_ymd_opt(2025, 1, 31).unwrap();
        let result = super::add_months(&date, 1);
        assert_eq!(result, Some("2025-02-28".to_string()));
    }

    // Tests for Transaction::effective_month
    #[test]
    fn test_effective_month_normal() {
        let tx = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2025-06-15".into(),
            description: "test".into(),
            category_name: "cat".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: false,
        };
        assert_eq!(tx.effective_month(), "2025-06");
    }

    #[test]
    fn test_effective_month_next_month() {
        let tx = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2025-06-15".into(),
            description: "test".into(),
            category_name: "cat".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: true,
        };
        assert_eq!(tx.effective_month(), "2025-07");
    }

    #[test]
    fn test_effective_month_december_overflow() {
        let tx = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2025-12-15".into(),
            description: "test".into(),
            category_name: "cat".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: true,
        };
        // December + next_month = January next year
        assert_eq!(tx.effective_month(), "2026-01");
    }

    #[test]
    fn test_effective_month_november_to_december() {
        let tx = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2025-11-15".into(),
            description: "test".into(),
            category_name: "cat".into(),
            user_category: None,
            amount: dec!(100),
            balance: dec!(100),
            currency: "DKK".into(),
            cleared: false,
            next_month: true,
        };
        // November + next_month = December same year
        assert_eq!(tx.effective_month(), "2025-12");
    }

    // Tests for Recurrence date calculations - edge cases
    #[test]
    fn test_monthly_calculate_next_date_november_to_december() {
        let result = Recurrence::Monthly(15).calculate_next_date("2025-11-15");
        assert_eq!(result, Some("2025-12-15".to_string()));
    }

    #[test]
    fn test_monthly_last_december_overflow() {
        let result = Recurrence::MonthlyLast.calculate_next_date("2025-12-31");
        assert_eq!(result, Some("2026-01-31".to_string()));
    }

    #[test]
    fn test_monthly_last_january_to_february() {
        let result = Recurrence::MonthlyLast.calculate_next_date("2025-01-31");
        assert_eq!(result, Some("2025-02-28".to_string()));
    }

    #[test]
    fn test_weekly_year_boundary() {
        let result = Recurrence::Weekly.calculate_next_date("2025-12-29");
        assert_eq!(result, Some("2026-01-05".to_string()));
    }

    #[test]
    fn test_biweekly_year_boundary() {
        let result = Recurrence::Biweekly.calculate_next_date("2025-12-22");
        assert_eq!(result, Some("2026-01-05".to_string()));
    }

    #[test]
    fn test_previous_date_monthly_february_to_january() {
        let result = Recurrence::Monthly(15).calculate_previous_date("2025-02-15");
        assert_eq!(result, Some("2025-01-15".to_string()));
    }

    #[test]
    fn test_previous_date_monthly_last_march_to_february() {
        let result = Recurrence::MonthlyLast.calculate_previous_date("2025-03-31");
        assert_eq!(result, Some("2025-02-28".to_string()));
    }

    // Tests for from_db_string edge cases
    #[test]
    fn test_from_db_string_monthly_invalid_number() {
        assert_eq!(Recurrence::from_db_string("monthly_abc"), None);
    }

    #[test]
    fn test_from_db_string_monthly_empty_suffix() {
        assert_eq!(Recurrence::from_db_string("monthly_"), None);
    }

    #[test]
    fn test_from_db_string_empty() {
        assert_eq!(Recurrence::from_db_string(""), None);
    }

    #[test]
    fn test_from_db_string_case_sensitive() {
        assert_eq!(Recurrence::from_db_string("Once"), None);
        assert_eq!(Recurrence::from_db_string("WEEKLY"), None);
    }

    // Test invalid date parsing
    #[test]
    fn test_calculate_next_date_invalid_date() {
        let result = Recurrence::Weekly.calculate_next_date("not-a-date");
        assert_eq!(result, None);
    }

    #[test]
    fn test_calculate_previous_date_invalid_date() {
        let result = Recurrence::Weekly.calculate_previous_date("not-a-date");
        assert_eq!(result, None);
    }
}
