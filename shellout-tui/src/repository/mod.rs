mod sqlite;

pub use sqlite::SqliteRepository;

#[cfg(test)]
mod mock;
#[cfg(test)]
pub use mock::MockRepository;

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Local};
use color_eyre::Result;
use rust_decimal::Decimal;

use crate::models::{Account, CategoryTarget, ScheduledTransaction, Transaction};

/// Repository trait for transaction-related database operations.
pub trait TransactionRepository {
    /// Load all transactions from the database.
    fn load_transactions(&self) -> Result<Vec<Transaction>>;
    /// Update the user category for a single transaction.
    fn update_user_category(&self, id: &str, category: &str) -> Result<()>;
    /// Update the user category for multiple transactions.
    fn update_user_category_bulk(&self, ids: &[&str], category: &str) -> Result<()>;
    /// Set the cleared status for a single transaction.
    fn set_cleared(&self, id: &str, cleared: bool) -> Result<()>;
    /// Set the cleared status for multiple transactions.
    fn set_cleared_bulk(&self, ids: &[&str], cleared: bool) -> Result<()>;
    /// Set the next_month flag for a single transaction.
    fn set_next_month(&self, id: &str, next_month: bool) -> Result<()>;
    /// Set the next_month flag for multiple transactions.
    fn set_next_month_bulk(&self, ids: &[&str], next_month: bool) -> Result<()>;
    /// Rename payee across all matching transactions. Returns affected transaction IDs.
    fn rename_payee(&self, old: &str, new: &str) -> Result<Vec<String>>;
    /// Set the notes for a single transaction. Pass `None` to clear.
    fn set_notes(&self, id: &str, notes: Option<&str>) -> Result<()>;
}

pub trait CategoryRepository {
    fn unassign_category(&self, category: &str) -> Result<Vec<String>>;
    fn reassign_category(&self, old: &str, new: &str) -> Result<Vec<String>>;
    fn rename_category(&self, old: &str, new: &str) -> Result<Vec<String>>;
    fn load_category_order(&self) -> Result<Vec<String>>;
    fn save_category_order(&self, categories: &[String]) -> Result<()>;
    fn load_hidden_categories(&self) -> Result<Vec<String>>;
    fn set_hidden(&self, category: &str, hidden: bool) -> Result<()>;
    fn load_ignored_categories(&self) -> Result<Vec<String>>;
    fn set_ignored(&self, category: &str, ignored: bool) -> Result<()>;
    fn load_inflow_categories(&self) -> Result<Vec<String>>;
    fn set_inflow(&self, category: &str, is_inflow: bool) -> Result<()>;
}

pub trait BudgetRepository {
    fn load_all_budgets(&self) -> Result<HashMap<String, HashMap<String, Decimal>>>;
    fn save_budget(&self, category: &str, month: &str, amount: Decimal) -> Result<()>;
    fn delete_budget(&self, category: &str, month: &str) -> Result<()>;
    fn load_targets(&self) -> Result<Vec<CategoryTarget>>;
    fn save_target(&self, target: &CategoryTarget) -> Result<()>;
    fn delete_target(&self, id: &str) -> Result<()>;
    fn load_folded_headers(&self) -> Result<Vec<String>>;
    fn set_folded(&self, header: &str, folded: bool) -> Result<()>;
}

pub trait ScheduleRepository {
    fn load_schedules(&self) -> Result<Vec<ScheduledTransaction>>;
    fn save_schedule(&self, schedule: &ScheduledTransaction) -> Result<()>;
    fn delete_schedule(&self, id: &str) -> Result<()>;
    fn rename_schedule_payee(&self, old: &str, new: &str) -> Result<Vec<String>>;
    fn update_next_date(&self, id: &str, next_date: &str) -> Result<()>;
    fn save_match(&self, schedule_id: &str, transaction_id: &str) -> Result<()>;
    fn load_matched_transaction_ids(&self) -> Result<HashSet<String>>;
    fn load_ignored_suggestions(&self) -> Result<HashSet<String>>;
    fn ignore_suggestion(&self, suggestion_id: &str) -> Result<()>;
}

pub trait AccountRepository {
    fn load_accounts(&self) -> Result<Vec<Account>>;
    fn load_archived(&self) -> Result<Vec<String>>;
    fn set_archived(&self, account: &str, archived: bool) -> Result<()>;
    fn load_order(&self) -> Result<Vec<String>>;
    fn save_order(&self, accounts: &[String]) -> Result<()>;
}

pub trait SettingsRepository {
    fn load_panel_sizes(&self) -> Result<(u16, u16)>;
    fn save_panel_sizes(&self, left: u16, right: u16) -> Result<()>;
    fn load_budget_start_date(&self) -> Result<Option<String>>;
    fn save_budget_start_date(&self, date: Option<&str>) -> Result<()>;
    fn load_buffer_target(&self) -> Result<Option<String>>;
    fn save_buffer_target(&self, value: Option<&str>) -> Result<()>;
    /// Returns the Synci API token (literal or `op://` reference), if set.
    fn load_synci_token(&self) -> Result<Option<String>>;
    /// Persists the Synci API token. Pass `None` to clear it.
    fn save_synci_token(&self, token: Option<&str>) -> Result<()>;
    /// Returns the Synci import cutover date (`YYYY-MM-DD`), if set.
    fn load_synci_import_after(&self) -> Result<Option<String>>;
    /// Persists the Synci import cutover date. Pass `None` to clear it.
    fn save_synci_import_after(&self, date: Option<&str>) -> Result<()>;
    /// Returns Synci account names to exclude from import.
    fn load_synci_exclude_accounts(&self) -> Result<Vec<String>>;
    fn save_last_sync(&self, ts: DateTime<Local>) -> Result<()>;
}

pub trait Repository:
    TransactionRepository
    + CategoryRepository
    + BudgetRepository
    + ScheduleRepository
    + AccountRepository
    + SettingsRepository
{
}
