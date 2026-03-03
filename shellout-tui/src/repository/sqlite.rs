use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Local};
use color_eyre::Result;
use rusqlite::Connection;
use rusqlite::session::Session;
use rust_decimal::Decimal;

use crate::db;
use crate::models::{Account, CategoryTarget, ScheduledTransaction, Transaction};
use crate::sync::manager::{SYNCED_TABLES, SyncManager};

use super::{
    AccountRepository, BudgetRepository, CategoryRepository, Repository, ScheduleRepository,
    SettingsRepository, TransactionRepository,
};

/// SQLite-backed repository with optional session-based sync.
pub struct SqliteRepository {
    db_path: PathBuf,
    sync_manager: Option<Arc<SyncManager>>,
}

impl SqliteRepository {
    pub fn new(db_path: PathBuf) -> Self {
        Self {
            db_path,
            sync_manager: None,
        }
    }

    /// Creates a repository with sync enabled.
    pub fn with_sync(db_path: PathBuf, sync_manager: Arc<SyncManager>) -> Self {
        Self {
            db_path,
            sync_manager: Some(sync_manager),
        }
    }

    /// Opens a connection without session tracking. Use for read-only operations.
    fn with_read_connection<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> Result<T>,
    {
        let conn = Connection::open(&self.db_path)?;
        f(&conn)
    }

    /// Opens a connection with session tracking for sync. Use for write operations.
    fn with_connection<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> Result<T>,
    {
        let conn = Connection::open(&self.db_path)?;
        if let Some(ref sync) = self.sync_manager {
            let mut session = Session::new(&conn)?;
            for table in SYNCED_TABLES {
                session.attach(Some(table))?;
            }
            let result = f(&conn)?;
            if let Some(bytes) = SyncManager::capture_session(&mut session) {
                sync.record_changeset(bytes);
            }
            Ok(result)
        } else {
            f(&conn)
        }
    }
}

impl TransactionRepository for SqliteRepository {
    fn load_transactions(&self) -> Result<Vec<Transaction>> {
        self.with_read_connection(db::load_transactions)
    }

    fn import_transactions(&self, path: &Path) -> Result<(usize, usize)> {
        self.with_connection(|conn| db::import_transactions(conn, &path.to_path_buf()))
    }

    fn update_user_category(&self, id: &str, category: &str) -> Result<()> {
        self.with_connection(|conn| db::update_user_category(conn, id, category))
    }

    fn update_user_category_bulk(&self, ids: &[&str], category: &str) -> Result<()> {
        self.with_connection(|conn| db::update_user_category_bulk(conn, ids, category))
    }

    fn set_cleared(&self, id: &str, cleared: bool) -> Result<()> {
        self.with_connection(|conn| db::set_transaction_cleared(conn, id, cleared))
    }

    fn set_cleared_bulk(&self, ids: &[&str], cleared: bool) -> Result<()> {
        self.with_connection(|conn| db::set_transactions_cleared_bulk(conn, ids, cleared))
    }

    fn set_next_month(&self, id: &str, next_month: bool) -> Result<()> {
        self.with_connection(|conn| db::set_transaction_next_month(conn, id, next_month))
    }

    fn set_next_month_bulk(&self, ids: &[&str], next_month: bool) -> Result<()> {
        self.with_connection(|conn| db::set_transactions_next_month_bulk(conn, ids, next_month))
    }

    fn rename_payee(&self, old: &str, new: &str) -> Result<Vec<String>> {
        self.with_connection(|conn| db::rename_payee(conn, old, new))
    }

    fn get_candidate_transactions(
        &self,
        schedule: &ScheduledTransaction,
    ) -> Result<Vec<Transaction>> {
        self.with_read_connection(|conn| db::get_candidate_transactions(conn, schedule))
    }
}

impl CategoryRepository for SqliteRepository {
    fn load_categories(&self) -> Result<Vec<String>> {
        self.with_read_connection(db::load_categories)
    }

    fn load_payees(&self) -> Result<Vec<String>> {
        self.with_read_connection(db::load_payees)
    }

    fn unassign_category(&self, category: &str) -> Result<Vec<String>> {
        self.with_connection(|conn| db::unassign_category(conn, category))
    }

    fn reassign_category(&self, old: &str, new: &str) -> Result<Vec<String>> {
        self.with_connection(|conn| db::reassign_category(conn, old, new))
    }

    fn rename_category(&self, old: &str, new: &str) -> Result<Vec<String>> {
        self.with_connection(|conn| db::rename_category(conn, old, new))
    }

    fn load_category_order(&self) -> Result<Vec<String>> {
        self.with_read_connection(db::load_category_order)
    }

    fn save_category_order(&self, categories: &[String]) -> Result<()> {
        self.with_connection(|conn| db::save_category_order(conn, categories))
    }

    fn load_hidden_categories(&self) -> Result<Vec<String>> {
        self.with_read_connection(db::load_hidden_categories)
    }

    fn set_hidden(&self, category: &str, hidden: bool) -> Result<()> {
        self.with_connection(|conn| {
            if hidden {
                db::hide_category(conn, category)
            } else {
                db::unhide_category(conn, category)
            }
        })
    }

    fn load_ignored_categories(&self) -> Result<Vec<String>> {
        self.with_read_connection(db::load_ignored_categories)
    }

    fn set_ignored(&self, category: &str, ignored: bool) -> Result<()> {
        self.with_connection(|conn| {
            if ignored {
                db::ignore_category(conn, category)
            } else {
                db::unignore_category(conn, category)
            }
        })
    }

    fn load_inflow_categories(&self) -> Result<Vec<String>> {
        self.with_read_connection(db::load_inflow_categories)
    }

    fn set_inflow(&self, category: &str, is_inflow: bool) -> Result<()> {
        self.with_connection(|conn| {
            if is_inflow {
                db::add_inflow_category(conn, category)
            } else {
                db::remove_inflow_category(conn, category)
            }
        })
    }
}

impl BudgetRepository for SqliteRepository {
    fn load_all_budgets(&self) -> Result<HashMap<String, HashMap<String, Decimal>>> {
        self.with_read_connection(db::load_all_budgets)
    }

    fn save_budget(&self, category: &str, month: &str, amount: Decimal) -> Result<()> {
        self.with_connection(|conn| db::save_budget(conn, category, month, amount))
    }

    fn delete_budget(&self, category: &str, month: &str) -> Result<()> {
        self.with_connection(|conn| db::delete_budget(conn, category, month))
    }

    fn load_targets(&self) -> Result<Vec<CategoryTarget>> {
        self.with_read_connection(db::load_category_targets)
    }

    fn save_target(&self, target: &CategoryTarget) -> Result<()> {
        self.with_connection(|conn| db::save_category_target(conn, target))
    }

    fn delete_target(&self, id: &str) -> Result<()> {
        self.with_connection(|conn| db::delete_category_target(conn, id))
    }

    fn load_folded_headers(&self) -> Result<Vec<String>> {
        self.with_read_connection(db::load_folded_headers)
    }

    fn set_folded(&self, header: &str, folded: bool) -> Result<()> {
        self.with_connection(|conn| {
            if folded {
                db::fold_header(conn, header)
            } else {
                db::unfold_header(conn, header)
            }
        })
    }
}

impl ScheduleRepository for SqliteRepository {
    fn load_schedules(&self) -> Result<Vec<ScheduledTransaction>> {
        self.with_read_connection(db::load_scheduled_transactions)
    }

    fn save_schedule(&self, schedule: &ScheduledTransaction) -> Result<()> {
        self.with_connection(|conn| db::save_scheduled_transaction(conn, schedule))
    }

    fn delete_schedule(&self, id: &str) -> Result<()> {
        self.with_connection(|conn| db::delete_scheduled_transaction(conn, id))
    }

    fn rename_schedule_payee(&self, old: &str, new: &str) -> Result<Vec<String>> {
        self.with_connection(|conn| db::rename_schedule_payee(conn, old, new))
    }

    fn update_next_date(&self, id: &str, next_date: &str) -> Result<()> {
        self.with_connection(|conn| db::update_schedule_next_date(conn, id, next_date))
    }

    fn save_match(&self, schedule_id: &str, transaction_id: &str) -> Result<()> {
        self.with_connection(|conn| db::save_schedule_match(conn, schedule_id, transaction_id))
    }

    fn load_matched_transaction_ids(&self) -> Result<HashSet<String>> {
        self.with_read_connection(db::load_matched_transaction_ids)
    }

    fn load_ignored_suggestions(&self) -> Result<HashSet<String>> {
        self.with_read_connection(db::load_ignored_recurring_suggestions)
    }

    fn ignore_suggestion(&self, suggestion_id: &str) -> Result<()> {
        self.with_connection(|conn| db::ignore_recurring_suggestion(conn, suggestion_id))
    }
}

impl AccountRepository for SqliteRepository {
    fn load_accounts(&self) -> Result<Vec<Account>> {
        self.with_read_connection(db::load_accounts)
    }

    fn load_archived(&self) -> Result<Vec<String>> {
        self.with_read_connection(db::load_archived_accounts)
    }

    fn set_archived(&self, account: &str, archived: bool) -> Result<()> {
        self.with_connection(|conn| {
            if archived {
                db::archive_account(conn, account)
            } else {
                db::unarchive_account(conn, account)
            }
        })
    }

    fn load_order(&self) -> Result<Vec<String>> {
        self.with_read_connection(db::load_account_order)
    }

    fn save_order(&self, accounts: &[String]) -> Result<()> {
        self.with_connection(|conn| db::save_account_order(conn, accounts))
    }
}

impl SettingsRepository for SqliteRepository {
    fn load_panel_sizes(&self) -> Result<(u16, u16)> {
        self.with_read_connection(db::load_panel_sizes)
    }

    fn save_panel_sizes(&self, left: u16, right: u16) -> Result<()> {
        self.with_connection(|conn| db::save_panel_sizes(conn, left, right))
    }

    fn load_budget_start_date(&self) -> Result<Option<String>> {
        self.with_read_connection(db::load_budget_start_date)
    }

    fn save_budget_start_date(&self, date: Option<&str>) -> Result<()> {
        self.with_connection(|conn| db::save_budget_start_date(conn, date))
    }

    fn load_buffer_target(&self) -> Result<Option<String>> {
        self.with_read_connection(db::load_buffer_target)
    }

    fn save_buffer_target(&self, value: Option<&str>) -> Result<()> {
        self.with_connection(|conn| db::save_buffer_target(conn, value))
    }

    fn load_server_config(&self) -> Result<Option<(String, String)>> {
        self.with_read_connection(db::load_server_config)
    }

    fn save_server_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        self.with_connection(|conn| db::save_server_setting(conn, key, value))
    }

    fn load_server_setting(&self, key: &str) -> Result<Option<String>> {
        self.with_read_connection(|conn| db::load_server_setting(conn, key))
    }

    fn save_last_sync(&self, ts: DateTime<Local>) -> Result<()> {
        self.with_connection(|conn| db::save_last_sync(conn, ts))
    }

    fn load_last_sync(&self) -> Result<Option<DateTime<Local>>> {
        self.with_read_connection(db::load_last_sync)
    }
}

impl Repository for SqliteRepository {}
