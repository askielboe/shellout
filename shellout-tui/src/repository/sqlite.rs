use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use chrono::{DateTime, Local};
use color_eyre::Result;
use rusqlite::Connection;
use rust_decimal::Decimal;
use shellout_core::db;

use crate::config::LocalConfig;
use crate::models::{Account, CategoryTarget, ScheduledTransaction, Transaction};

/// SQLite-backed repository — the production data layer.
///
/// Holds the path to the SQLite database (for everything synced — budgets,
/// schedules, categories, transactions, etc.) and a [`LocalConfig`] for
/// TUI-only settings (panel sizes, the Synci token, `last_sync`,
/// `db_path` itself). The TOML config file is the source of truth for
/// those — they live alongside the DB on disk but are stored separately
/// because they don't need to sync, never did, and the user already
/// has them in `~/.config/shellout/config.toml`.
pub struct SqliteRepository {
    db_path: PathBuf,
    config: RefCell<LocalConfig>,
}

impl SqliteRepository {
    pub fn new(db_path: PathBuf, config: LocalConfig) -> Self {
        Self {
            db_path,
            config: RefCell::new(config),
        }
    }

    fn with_connection<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> std::result::Result<T, db::DbError>,
    {
        let conn = Connection::open(&self.db_path)?;
        Ok(f(&conn)?)
    }

    fn save_config(&self) -> Result<()> {
        self.config.borrow().save()
    }
}

impl SqliteRepository {
    pub(crate) fn load_transactions(&self) -> Result<Vec<Transaction>> {
        self.with_connection(db::load_all_transactions)
    }

    pub(crate) fn update_user_category(&self, id: &str, category: &str) -> Result<()> {
        self.with_connection(|conn| db::update_user_category(conn, id, category))
    }

    pub(crate) fn update_user_category_bulk(&self, ids: &[&str], category: &str) -> Result<()> {
        self.with_connection(|conn| db::update_user_category_bulk(conn, ids, category))
    }

    pub(crate) fn set_cleared(&self, id: &str, cleared: bool) -> Result<()> {
        self.with_connection(|conn| db::set_transaction_cleared(conn, id, cleared))
    }

    pub(crate) fn set_cleared_bulk(&self, ids: &[&str], cleared: bool) -> Result<()> {
        self.with_connection(|conn| db::set_transactions_cleared_bulk(conn, ids, cleared))
    }

    pub(crate) fn set_next_month(&self, id: &str, next_month: bool) -> Result<()> {
        self.with_connection(|conn| db::set_transaction_next_month(conn, id, next_month))
    }

    pub(crate) fn set_next_month_bulk(&self, ids: &[&str], next_month: bool) -> Result<()> {
        self.with_connection(|conn| db::set_transactions_next_month_bulk(conn, ids, next_month))
    }

    pub(crate) fn rename_payee(&self, old: &str, new: &str) -> Result<Vec<String>> {
        self.with_connection(|conn| db::rename_payee(conn, old, new))
    }

    pub(crate) fn set_notes(&self, id: &str, notes: Option<&str>) -> Result<()> {
        self.with_connection(|conn| db::set_transaction_notes(conn, id, notes))
    }
}

impl SqliteRepository {
    pub(crate) fn unassign_category(&self, category: &str) -> Result<Vec<String>> {
        self.with_connection(|conn| db::unassign_category(conn, category))
    }

    pub(crate) fn reassign_category(&self, old: &str, new: &str) -> Result<Vec<String>> {
        self.with_connection(|conn| db::reassign_category(conn, old, new))
    }

    pub(crate) fn rename_category(&self, old: &str, new: &str) -> Result<Vec<String>> {
        self.with_connection(|conn| db::rename_category(conn, old, new))
    }

    pub(crate) fn load_category_order(&self) -> Result<Vec<String>> {
        self.with_connection(db::load_category_order)
    }

    pub(crate) fn save_category_order(&self, categories: &[String]) -> Result<()> {
        self.with_connection(|conn| db::save_category_order(conn, categories))
    }

    pub(crate) fn load_hidden_categories(&self) -> Result<Vec<String>> {
        self.with_connection(db::load_hidden_categories)
    }

    pub(crate) fn set_hidden(&self, category: &str, hidden: bool) -> Result<()> {
        self.with_connection(|conn| {
            if hidden {
                db::hide_category(conn, category)
            } else {
                db::unhide_category(conn, category)
            }
        })
    }

    pub(crate) fn load_ignored_categories(&self) -> Result<Vec<String>> {
        self.with_connection(db::load_ignored_categories)
    }

    pub(crate) fn set_ignored(&self, category: &str, ignored: bool) -> Result<()> {
        self.with_connection(|conn| {
            if ignored {
                db::ignore_category(conn, category)
            } else {
                db::unignore_category(conn, category)
            }
        })
    }

    pub(crate) fn load_inflow_categories(&self) -> Result<Vec<String>> {
        self.with_connection(db::load_inflow_categories)
    }

    pub(crate) fn set_inflow(&self, category: &str, is_inflow: bool) -> Result<()> {
        self.with_connection(|conn| {
            if is_inflow {
                db::add_inflow_category(conn, category)
            } else {
                db::remove_inflow_category(conn, category)
            }
        })
    }
}

impl SqliteRepository {
    pub(crate) fn load_all_budgets(&self) -> Result<HashMap<String, HashMap<String, Decimal>>> {
        self.with_connection(db::load_all_budgets)
    }

    pub(crate) fn save_budget(&self, category: &str, month: &str, amount: Decimal) -> Result<()> {
        self.with_connection(|conn| db::save_budget(conn, category, month, amount))
    }

    pub(crate) fn delete_budget(&self, category: &str, month: &str) -> Result<()> {
        self.with_connection(|conn| db::delete_budget(conn, category, month))
    }

    pub(crate) fn load_targets(&self) -> Result<Vec<CategoryTarget>> {
        self.with_connection(db::load_category_targets)
    }

    pub(crate) fn save_target(&self, target: &CategoryTarget) -> Result<()> {
        self.with_connection(|conn| db::save_category_target(conn, target))
    }

    pub(crate) fn delete_target(&self, id: &str) -> Result<()> {
        self.with_connection(|conn| db::delete_category_target(conn, id))
    }

    pub(crate) fn load_folded_headers(&self) -> Result<Vec<String>> {
        self.with_connection(db::load_folded_headers)
    }

    pub(crate) fn set_folded(&self, header: &str, folded: bool) -> Result<()> {
        self.with_connection(|conn| {
            if folded {
                db::fold_header(conn, header)
            } else {
                db::unfold_header(conn, header)
            }
        })
    }
}

impl SqliteRepository {
    pub(crate) fn load_schedules(&self) -> Result<Vec<ScheduledTransaction>> {
        self.with_connection(db::load_scheduled_transactions)
    }

    pub(crate) fn save_schedule(&self, schedule: &ScheduledTransaction) -> Result<()> {
        self.with_connection(|conn| db::save_scheduled_transaction(conn, schedule))
    }

    pub(crate) fn delete_schedule(&self, id: &str) -> Result<()> {
        self.with_connection(|conn| db::delete_scheduled_transaction(conn, id))
    }

    pub(crate) fn rename_schedule_payee(&self, old: &str, new: &str) -> Result<Vec<String>> {
        self.with_connection(|conn| db::rename_schedule_payee(conn, old, new))
    }

    pub(crate) fn update_next_date(&self, id: &str, next_date: &str) -> Result<()> {
        self.with_connection(|conn| db::update_schedule_next_date(conn, id, next_date))
    }

    pub(crate) fn save_match(&self, schedule_id: &str, transaction_id: &str) -> Result<()> {
        self.with_connection(|conn| db::save_schedule_match(conn, schedule_id, transaction_id))
    }

    pub(crate) fn load_matched_transaction_ids(&self) -> Result<HashSet<String>> {
        self.with_connection(db::load_matched_transaction_ids)
    }

    pub(crate) fn load_ignored_suggestions(&self) -> Result<HashSet<String>> {
        self.with_connection(db::load_ignored_recurring_suggestions)
    }

    pub(crate) fn ignore_suggestion(&self, suggestion_id: &str) -> Result<()> {
        self.with_connection(|conn| db::ignore_recurring_suggestion(conn, suggestion_id))
    }
}

impl SqliteRepository {
    pub(crate) fn load_accounts(&self) -> Result<Vec<Account>> {
        self.with_connection(db::load_accounts)
    }

    pub(crate) fn load_archived(&self) -> Result<Vec<String>> {
        self.with_connection(db::load_archived_accounts)
    }

    pub(crate) fn set_archived(&self, account: &str, archived: bool) -> Result<()> {
        self.with_connection(|conn| {
            if archived {
                db::archive_account(conn, account)
            } else {
                db::unarchive_account(conn, account)
            }
        })
    }

    pub(crate) fn load_order(&self) -> Result<Vec<String>> {
        self.with_connection(db::load_account_order)
    }

    pub(crate) fn save_order(&self, accounts: &[String]) -> Result<()> {
        self.with_connection(|conn| db::save_account_order(conn, accounts))
    }
}

impl SqliteRepository {
    // Panel sizes, the Synci token, and last_sync are TUI-local settings
    // persisted to the TOML config file (the user's existing storage). They
    // don't go through SQLite.
    pub(crate) fn load_panel_sizes(&self) -> Result<(u16, u16)> {
        Ok(self.config.borrow().panel_sizes())
    }

    pub(crate) fn save_panel_sizes(&self, left: u16, right: u16) -> Result<()> {
        {
            let mut cfg = self.config.borrow_mut();
            cfg.left_panel_width = Some(left);
            cfg.right_panel_width = Some(right);
        }
        self.save_config()
    }

    pub(crate) fn load_synci_token(&self) -> Result<Option<String>> {
        Ok(self.config.borrow().synci_token.clone())
    }

    pub(crate) fn save_synci_token(&self, token: Option<&str>) -> Result<()> {
        {
            let mut cfg = self.config.borrow_mut();
            cfg.synci_token = token.map(|s| s.to_string());
        }
        self.save_config()
    }

    pub(crate) fn load_synci_import_after(&self) -> Result<Option<String>> {
        Ok(self.config.borrow().synci_import_after.clone())
    }

    pub(crate) fn save_synci_import_after(&self, date: Option<&str>) -> Result<()> {
        {
            let mut cfg = self.config.borrow_mut();
            cfg.synci_import_after = date.map(|s| s.to_string());
        }
        self.save_config()
    }

    pub(crate) fn load_synci_exclude_accounts(&self) -> Result<Vec<String>> {
        Ok(self.config.borrow().synci_exclude_accounts.clone())
    }

    pub(crate) fn save_last_sync(&self, ts: DateTime<Local>) -> Result<()> {
        {
            let mut cfg = self.config.borrow_mut();
            cfg.set_last_sync(ts);
        }
        self.save_config()
    }

    // budget_start_date and buffer_target are stored in the SQLite settings
    // table because they're domain settings — they affect computed budget
    // values and would have been synced across devices if sync still existed.
    pub(crate) fn load_budget_start_date(&self) -> Result<Option<String>> {
        self.with_connection(db::load_budget_start_date)
    }

    pub(crate) fn save_budget_start_date(&self, date: Option<&str>) -> Result<()> {
        self.with_connection(|conn| db::save_budget_start_date(conn, date))
    }

    pub(crate) fn load_buffer_target(&self) -> Result<Option<String>> {
        self.with_connection(db::load_buffer_target)
    }

    pub(crate) fn save_buffer_target(&self, value: Option<&str>) -> Result<()> {
        self.with_connection(|conn| db::save_buffer_target(conn, value))
    }
}
