use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use chrono::{DateTime, Local};
use color_eyre::Result;
use rust_decimal::Decimal;

use crate::models::{Account, CategoryTarget, ScheduledTransaction, Transaction};

use super::{
    AccountRepository, BudgetRepository, CategoryRepository, Repository, ScheduleRepository,
    SettingsRepository, TransactionRepository,
};

/// Mock repository for testing that stores data in memory.
#[derive(Default)]
pub struct MockRepository {
    transactions: RefCell<Vec<Transaction>>,
    categories: RefCell<Vec<String>>,
    payees: RefCell<Vec<String>>,
    category_order: RefCell<Vec<String>>,
    hidden_categories: RefCell<Vec<String>>,
    ignored_categories: RefCell<Vec<String>>,
    inflow_categories: RefCell<Vec<String>>,
    budgets: RefCell<HashMap<String, HashMap<String, Decimal>>>,
    targets: RefCell<Vec<CategoryTarget>>,
    folded_headers: RefCell<Vec<String>>,
    schedules: RefCell<Vec<ScheduledTransaction>>,
    matched_transaction_ids: RefCell<HashSet<String>>,
    ignored_suggestions: RefCell<HashSet<String>>,
    accounts: RefCell<Vec<Account>>,
    archived_accounts: RefCell<Vec<String>>,
    account_order: RefCell<Vec<String>>,
    panel_sizes: RefCell<(u16, u16)>,
    budget_start_date: RefCell<Option<String>>,
    buffer_target: RefCell<Option<String>>,
    server_config: RefCell<Option<(String, String)>>,
    last_sync: RefCell<Option<DateTime<Local>>>,
}

impl MockRepository {
    /// Create a new empty mock repository.
    pub fn new() -> Self {
        Self::default()
    }
}

impl TransactionRepository for MockRepository {
    fn load_transactions(&self) -> Result<Vec<Transaction>> {
        Ok(self.transactions.borrow().clone())
    }

    fn import_transactions(&self, _path: &Path) -> Result<(usize, usize)> {
        // Mock import does nothing - tests should set up data directly
        Ok((0, 0))
    }

    fn update_user_category(&self, id: &str, category: &str) -> Result<()> {
        let mut transactions = self.transactions.borrow_mut();
        if let Some(t) = transactions.iter_mut().find(|t| t.id == id) {
            t.user_category = if category.is_empty() {
                None
            } else {
                Some(category.to_string())
            };
        }
        Ok(())
    }

    fn update_user_category_bulk(&self, ids: &[&str], category: &str) -> Result<()> {
        let mut transactions = self.transactions.borrow_mut();
        let cat = if category.is_empty() {
            None
        } else {
            Some(category.to_string())
        };
        for t in transactions.iter_mut() {
            if ids.contains(&t.id.as_str()) {
                t.user_category = cat.clone();
            }
        }
        Ok(())
    }

    fn set_cleared(&self, id: &str, cleared: bool) -> Result<()> {
        let mut transactions = self.transactions.borrow_mut();
        if let Some(t) = transactions.iter_mut().find(|t| t.id == id) {
            t.cleared = cleared;
        }
        Ok(())
    }

    fn set_cleared_bulk(&self, ids: &[&str], cleared: bool) -> Result<()> {
        let mut transactions = self.transactions.borrow_mut();
        for t in transactions.iter_mut() {
            if ids.contains(&t.id.as_str()) {
                t.cleared = cleared;
            }
        }
        Ok(())
    }

    fn set_next_month(&self, id: &str, next_month: bool) -> Result<()> {
        let mut transactions = self.transactions.borrow_mut();
        if let Some(t) = transactions.iter_mut().find(|t| t.id == id) {
            t.next_month = next_month;
        }
        Ok(())
    }

    fn set_next_month_bulk(&self, ids: &[&str], next_month: bool) -> Result<()> {
        let mut transactions = self.transactions.borrow_mut();
        for t in transactions.iter_mut() {
            if ids.contains(&t.id.as_str()) {
                t.next_month = next_month;
            }
        }
        Ok(())
    }

    fn rename_payee(&self, old: &str, new: &str) -> Result<Vec<String>> {
        let mut transactions = self.transactions.borrow_mut();
        let mut affected = Vec::new();
        for t in transactions.iter_mut() {
            if t.description == old {
                t.description = new.to_string();
                affected.push(t.id.clone());
            }
        }
        Ok(affected)
    }

    fn get_candidate_transactions(
        &self,
        schedule: &ScheduledTransaction,
    ) -> Result<Vec<Transaction>> {
        let transactions = self.transactions.borrow();
        let candidates: Vec<_> = transactions
            .iter()
            .filter(|t| t.description == schedule.description)
            .cloned()
            .collect();
        Ok(candidates)
    }
}

impl CategoryRepository for MockRepository {
    fn load_categories(&self) -> Result<Vec<String>> {
        Ok(self.categories.borrow().clone())
    }

    fn load_payees(&self) -> Result<Vec<String>> {
        Ok(self.payees.borrow().clone())
    }

    fn unassign_category(&self, category: &str) -> Result<Vec<String>> {
        let mut transactions = self.transactions.borrow_mut();
        let mut affected = Vec::new();
        for t in transactions.iter_mut() {
            if t.user_category.as_deref() == Some(category) {
                t.user_category = None;
                affected.push(t.id.clone());
            }
        }
        Ok(affected)
    }

    fn reassign_category(&self, old: &str, new: &str) -> Result<Vec<String>> {
        let mut transactions = self.transactions.borrow_mut();
        let mut affected = Vec::new();
        for t in transactions.iter_mut() {
            if t.user_category.as_deref() == Some(old) {
                t.user_category = Some(new.to_string());
                affected.push(t.id.clone());
            }
        }
        Ok(affected)
    }

    fn rename_category(&self, old: &str, new: &str) -> Result<Vec<String>> {
        self.reassign_category(old, new)
    }

    fn load_category_order(&self) -> Result<Vec<String>> {
        Ok(self.category_order.borrow().clone())
    }

    fn save_category_order(&self, categories: &[String]) -> Result<()> {
        *self.category_order.borrow_mut() = categories.to_vec();
        Ok(())
    }

    fn load_hidden_categories(&self) -> Result<Vec<String>> {
        Ok(self.hidden_categories.borrow().clone())
    }

    fn set_hidden(&self, category: &str, hidden: bool) -> Result<()> {
        let mut cats = self.hidden_categories.borrow_mut();
        if hidden {
            if !cats.contains(&category.to_string()) {
                cats.push(category.to_string());
            }
        } else {
            cats.retain(|c| c != category);
        }
        Ok(())
    }

    fn load_ignored_categories(&self) -> Result<Vec<String>> {
        Ok(self.ignored_categories.borrow().clone())
    }

    fn set_ignored(&self, category: &str, ignored: bool) -> Result<()> {
        let mut cats = self.ignored_categories.borrow_mut();
        if ignored {
            if !cats.contains(&category.to_string()) {
                cats.push(category.to_string());
            }
        } else {
            cats.retain(|c| c != category);
        }
        Ok(())
    }

    fn load_inflow_categories(&self) -> Result<Vec<String>> {
        Ok(self.inflow_categories.borrow().clone())
    }

    fn set_inflow(&self, category: &str, is_inflow: bool) -> Result<()> {
        let mut cats = self.inflow_categories.borrow_mut();
        if is_inflow {
            if !cats.contains(&category.to_string()) {
                cats.push(category.to_string());
            }
        } else {
            cats.retain(|c| c != category);
        }
        Ok(())
    }
}

impl BudgetRepository for MockRepository {
    fn load_all_budgets(&self) -> Result<HashMap<String, HashMap<String, Decimal>>> {
        Ok(self.budgets.borrow().clone())
    }

    fn save_budget(&self, category: &str, month: &str, amount: Decimal) -> Result<()> {
        let mut budgets = self.budgets.borrow_mut();
        budgets
            .entry(month.to_string())
            .or_default()
            .insert(category.to_string(), amount);
        Ok(())
    }

    fn delete_budget(&self, category: &str, month: &str) -> Result<()> {
        let mut budgets = self.budgets.borrow_mut();
        if let Some(m) = budgets.get_mut(month) {
            m.remove(category);
        }
        Ok(())
    }

    fn load_targets(&self) -> Result<Vec<CategoryTarget>> {
        Ok(self.targets.borrow().clone())
    }

    fn save_target(&self, target: &CategoryTarget) -> Result<()> {
        let mut targets = self.targets.borrow_mut();
        targets.retain(|t| t.id != target.id);
        targets.push(target.clone());
        Ok(())
    }

    fn delete_target(&self, id: &str) -> Result<()> {
        let mut targets = self.targets.borrow_mut();
        targets.retain(|t| t.id != id);
        Ok(())
    }

    fn load_folded_headers(&self) -> Result<Vec<String>> {
        Ok(self.folded_headers.borrow().clone())
    }

    fn set_folded(&self, header: &str, folded: bool) -> Result<()> {
        let mut headers = self.folded_headers.borrow_mut();
        if folded {
            if !headers.contains(&header.to_string()) {
                headers.push(header.to_string());
            }
        } else {
            headers.retain(|h| h != header);
        }
        Ok(())
    }
}

impl ScheduleRepository for MockRepository {
    fn load_schedules(&self) -> Result<Vec<ScheduledTransaction>> {
        Ok(self.schedules.borrow().clone())
    }

    fn save_schedule(&self, schedule: &ScheduledTransaction) -> Result<()> {
        let mut schedules = self.schedules.borrow_mut();
        schedules.retain(|s| s.id != schedule.id);
        schedules.push(schedule.clone());
        Ok(())
    }

    fn delete_schedule(&self, id: &str) -> Result<()> {
        let mut schedules = self.schedules.borrow_mut();
        schedules.retain(|s| s.id != id);
        Ok(())
    }

    fn rename_schedule_payee(&self, old: &str, new: &str) -> Result<Vec<String>> {
        let mut schedules = self.schedules.borrow_mut();
        let mut affected = Vec::new();
        for s in schedules.iter_mut() {
            if s.description == old {
                s.description = new.to_string();
                affected.push(s.id.clone());
            }
        }
        Ok(affected)
    }

    fn update_next_date(&self, id: &str, next_date: &str) -> Result<()> {
        let mut schedules = self.schedules.borrow_mut();
        if let Some(s) = schedules.iter_mut().find(|s| s.id == id) {
            s.next_date = next_date.to_string();
        }
        Ok(())
    }

    fn save_match(&self, _schedule_id: &str, transaction_id: &str) -> Result<()> {
        let mut matched = self.matched_transaction_ids.borrow_mut();
        matched.insert(transaction_id.to_string());
        Ok(())
    }

    fn load_matched_transaction_ids(&self) -> Result<HashSet<String>> {
        Ok(self.matched_transaction_ids.borrow().clone())
    }

    fn load_ignored_suggestions(&self) -> Result<HashSet<String>> {
        Ok(self.ignored_suggestions.borrow().clone())
    }

    fn ignore_suggestion(&self, suggestion_id: &str) -> Result<()> {
        let mut ignored = self.ignored_suggestions.borrow_mut();
        ignored.insert(suggestion_id.to_string());
        Ok(())
    }
}

impl AccountRepository for MockRepository {
    fn load_accounts(&self) -> Result<Vec<Account>> {
        Ok(self.accounts.borrow().clone())
    }

    fn load_archived(&self) -> Result<Vec<String>> {
        Ok(self.archived_accounts.borrow().clone())
    }

    fn set_archived(&self, account: &str, archived: bool) -> Result<()> {
        let mut accounts = self.archived_accounts.borrow_mut();
        if archived {
            if !accounts.contains(&account.to_string()) {
                accounts.push(account.to_string());
            }
        } else {
            accounts.retain(|a| a != account);
        }
        Ok(())
    }

    fn load_order(&self) -> Result<Vec<String>> {
        Ok(self.account_order.borrow().clone())
    }

    fn save_order(&self, accounts: &[String]) -> Result<()> {
        *self.account_order.borrow_mut() = accounts.to_vec();
        Ok(())
    }
}

impl SettingsRepository for MockRepository {
    fn load_panel_sizes(&self) -> Result<(u16, u16)> {
        Ok(*self.panel_sizes.borrow())
    }

    fn save_panel_sizes(&self, left: u16, right: u16) -> Result<()> {
        *self.panel_sizes.borrow_mut() = (left, right);
        Ok(())
    }

    fn load_budget_start_date(&self) -> Result<Option<String>> {
        Ok(self.budget_start_date.borrow().clone())
    }

    fn save_budget_start_date(&self, date: Option<&str>) -> Result<()> {
        *self.budget_start_date.borrow_mut() = date.map(|s| s.to_string());
        Ok(())
    }

    fn load_buffer_target(&self) -> Result<Option<String>> {
        Ok(self.buffer_target.borrow().clone())
    }

    fn save_buffer_target(&self, value: Option<&str>) -> Result<()> {
        *self.buffer_target.borrow_mut() = value.map(|s| s.to_string());
        Ok(())
    }

    fn load_server_config(&self) -> Result<Option<(String, String)>> {
        Ok(self.server_config.borrow().clone())
    }

    fn save_server_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        let mut config = self.server_config.borrow_mut();
        let (mut url, mut api_key) = config.take().unwrap_or_default();
        match key {
            "url" => url = value.unwrap_or_default().to_string(),
            "api_key" => api_key = value.unwrap_or_default().to_string(),
            _ => {}
        }
        if !url.is_empty() || !api_key.is_empty() {
            *config = Some((url, api_key));
        }
        Ok(())
    }

    fn load_server_setting(&self, key: &str) -> Result<Option<String>> {
        let config = self.server_config.borrow();
        match (key, config.as_ref()) {
            ("url", Some((u, _))) => Ok(Some(u.clone())),
            ("api_key", Some((_, k))) => Ok(Some(k.clone())),
            _ => Ok(None),
        }
    }

    fn save_last_sync(&self, ts: DateTime<Local>) -> Result<()> {
        *self.last_sync.borrow_mut() = Some(ts);
        Ok(())
    }

    fn load_last_sync(&self) -> Result<Option<DateTime<Local>>> {
        Ok(*self.last_sync.borrow())
    }
}

impl Repository for MockRepository {}
