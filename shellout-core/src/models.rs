use rust_decimal::Decimal;
use rust_decimal_macros::dec;

/// A financial transaction record.
///
/// Represents a single transaction with its metadata, categorization,
/// and approval status. The `user_category` field stores manual overrides
/// while `category_name` preserves the original imported category.
#[derive(Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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
    /// Free-text note attached to this transaction.
    pub notes: Option<String>,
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

/// Defines how often a scheduled transaction repeats.
///
/// `Monthly(day)` specifies the day of month (1-31), while `MonthlyLast`
/// always schedules on the last day of each month.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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

    /// Returns average monthly frequency for budget calculations.
    pub fn occurrences_per_month(&self) -> Decimal {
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

/// A recurring or one-time scheduled transaction.
///
/// Used for budgeting obligations and matching against actual transactions.
#[derive(Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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

/// Obligation funding status for a budget category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ObligationStatus {
    Green,
    Yellow,
    Red,
    Hidden,
}

impl ObligationStatus {
    /// Returns the worse of two obligation statuses, ignoring `Hidden`.
    pub fn worst(self, other: Self) -> Self {
        if self == Self::Hidden {
            other
        } else if other == Self::Hidden {
            self
        } else {
            self.max(other)
        }
    }
}

/// Per-category budget summary for a single month.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CategorySum {
    pub category: String,
    pub rollover: Decimal,
    pub inflow: Decimal,
    pub outflow: Decimal,
    pub budget: Option<Decimal>,
    pub avg_12m_spending: Option<Decimal>,
    pub scheduled_due: Decimal,
    pub scheduled_savings_needed: Decimal,
    /// Accumulated savings already reserved for future scheduled payments
    pub scheduled_savings_accumulated: Decimal,
    pub target_needed: Decimal,
    pub all_cleared: bool,
}

impl CategorySum {
    /// Net activity for the month (inflow - outflow).
    pub fn net(&self) -> Decimal {
        self.inflow - self.outflow
    }

    /// Total balance including rollover, activity, and budget.
    pub fn balance(&self) -> Decimal {
        self.rollover + self.net() + self.budget.unwrap_or(Decimal::ZERO)
    }

    /// Total obligations (scheduled due + scheduled savings + accumulated savings + target savings).
    pub fn obligations(&self) -> Decimal {
        self.scheduled_due
            + self.scheduled_savings_needed
            + self.scheduled_savings_accumulated
            + self.target_needed
    }

    /// Available to spend freely: balance minus obligations, clamped to zero.
    ///
    /// If balance is negative, returns balance (showing overspend).
    /// Otherwise, returns balance minus obligations, floored at zero.
    pub fn available(&self) -> Decimal {
        let balance = self.balance();
        if balance < Decimal::ZERO {
            balance
        } else {
            (balance - self.obligations()).max(Decimal::ZERO)
        }
    }

    /// How much you need to budget this month to stay on track.
    pub fn needed(&self) -> Decimal {
        // scheduled_due can be covered by existing funds (rollover + net)
        // Note: net can be negative (overspending), which increases the uncovered amount
        let available_for_due = self.rollover + self.net();
        let uncovered_due = (self.scheduled_due - available_for_due).max(Decimal::ZERO);

        // For savings, the status check uses: budget + net >= savings_need
        // So we need: budget >= savings_need - net
        // When net is negative, this increases the needed amount
        let savings_need = self.scheduled_savings_needed + self.target_needed;
        let needed_for_savings = (savings_need - self.net()).max(Decimal::ZERO);

        // Return the maximum of the two requirements
        uncovered_due.max(needed_for_savings)
    }

    /// Determines the obligation funding status indicator color.
    pub fn obligation_status(&self) -> ObligationStatus {
        let obligations = self.obligations();
        if obligations == Decimal::ZERO {
            return ObligationStatus::Hidden;
        }

        // Red: can't cover immediate payments with total balance
        let balance = self.balance();
        if balance < self.scheduled_due {
            return ObligationStatus::Red;
        }

        // For savings obligations, check if this month's contribution covers the need
        // scheduled_savings_needed already accounts for accumulated savings,
        // so we compare against budget + net (this month's contribution), not total balance
        let savings_contribution = self.budget.unwrap_or(Decimal::ZERO) + self.net();
        let savings_need = self.scheduled_savings_needed + self.target_needed;

        if savings_contribution >= savings_need {
            ObligationStatus::Green
        } else {
            ObligationStatus::Yellow
        }
    }
}

/// A monthly data point for sparkline visualization.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MonthlyDataPoint {
    /// Month string (YYYY-MM)
    pub month: String,
    /// Total income for the month
    pub income: Decimal,
    /// Total spending for the month
    pub spending: Decimal,
}

/// Stats for a budget category across time periods.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CategoryStats {
    /// Average spending across all time
    pub avg_all_time: Decimal,
    /// Average spending over the last 12 months
    pub avg_12_months: Decimal,
    /// Average spending over the last 6 months
    pub avg_6_months: Decimal,
    /// Average spending over the last 3 months
    pub avg_3_months: Decimal,
    /// Monthly data points for sparkline visualization
    pub monthly_data: Vec<MonthlyDataPoint>,
}

/// A bank account with its current balance.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Account {
    /// Account display name.
    pub name: String,
    /// Most recent balance.
    pub balance: Decimal,
    /// Currency code (e.g. "DKK").
    pub currency: String,
}

// ---------------------------------------------------------------------------
// JSON import types (serde feature only)
// ---------------------------------------------------------------------------

#[cfg(feature = "serde")]
fn deserialize_nullable_decimal<'de, D>(deserializer: D) -> Result<Decimal, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    Option::<Decimal>::deserialize(deserializer).map(|opt| opt.unwrap_or(Decimal::ZERO))
}

/// Raw transaction data as imported from JSON files.
///
/// Fields use PascalCase to match the import format. Optional fields
/// default to sensible values during conversion to [`Transaction`].
#[cfg(feature = "serde")]
#[derive(serde::Deserialize)]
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

#[cfg(feature = "serde")]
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
            notes: None,
        }
    }
}

#[cfg(all(test, feature = "serde"))]
mod tests;
