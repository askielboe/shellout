use std::collections::HashMap;
use std::path::PathBuf;

use rust_decimal::Decimal;

use crate::models::{Account, ScheduledTransaction, Transaction};

#[allow(dead_code)]
pub struct AppState {
    pub all_transactions: Vec<Transaction>,
    pub filtered_indices: Vec<usize>,
    pub accounts: Vec<Account>,
    pub archived_account_names: Vec<String>,
    pub schedules: Vec<ScheduledTransaction>,

    pub account_order: Vec<String>,
    pub category_order: Vec<String>,
    pub hidden_categories: Vec<String>,
    pub ignored_categories: Vec<String>,
    pub folded_headers: Vec<String>,

    pub budgets: HashMap<String, Decimal>,

    pub db_path: PathBuf,
}

impl AppState {
    pub fn new(
        transactions: Vec<Transaction>,
        accounts: Vec<Account>,
        archived_account_names: Vec<String>,
        account_order: Vec<String>,
        category_order: Vec<String>,
        hidden_categories: Vec<String>,
        ignored_categories: Vec<String>,
        folded_headers: Vec<String>,
        schedules: Vec<ScheduledTransaction>,
        db_path: PathBuf,
    ) -> Self {
        let len = transactions.len();
        Self {
            all_transactions: transactions,
            filtered_indices: (0..len).collect(),
            accounts,
            archived_account_names,
            schedules,
            account_order,
            category_order,
            hidden_categories,
            ignored_categories,
            folded_headers,
            budgets: HashMap::new(),
            db_path,
        }
    }

    pub fn visible_transactions(&self) -> impl Iterator<Item = &Transaction> {
        self.filtered_indices
            .iter()
            .map(|&i| &self.all_transactions[i])
    }

    #[allow(dead_code)]
    pub fn selected_transaction(&self, index: usize) -> Option<&Transaction> {
        self.filtered_indices
            .get(index)
            .map(|&i| &self.all_transactions[i])
    }

    #[allow(dead_code)]
    pub fn selected_transaction_mut(&mut self, index: usize) -> Option<&mut Transaction> {
        self.filtered_indices
            .get(index)
            .copied()
            .map(|i| &mut self.all_transactions[i])
    }

    #[allow(dead_code)]
    pub fn update_filter(&mut self, account: Option<&str>) {
        self.filtered_indices = self
            .all_transactions
            .iter()
            .enumerate()
            .filter(|(_, t)| account.map_or(true, |a| t.account_name == a))
            .map(|(i, _)| i)
            .collect();
    }

    #[allow(dead_code)]
    pub fn active_accounts(&self) -> Vec<&Account> {
        self.accounts
            .iter()
            .filter(|a| !self.archived_account_names.contains(&a.name))
            .collect()
    }

    #[allow(dead_code)]
    pub fn archived_accounts(&self) -> Vec<&Account> {
        self.accounts
            .iter()
            .filter(|a| self.archived_account_names.contains(&a.name))
            .collect()
    }
}
