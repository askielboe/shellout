use color_eyre::Result;

use crate::action::Action;
use crate::db::save_budget_start_date;
use crate::modals::{CategorySearchModal, SimilarTransactionsModal, TransactionSearchModal};

use super::super::{ActiveModal, App, Focus, ViewMode};

impl App {
    pub(crate) fn handle_search_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::OpenTransactionSearch => {
                let transactions: Vec<(usize, _)> = self
                    .filtered_indices
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &idx)| {
                        self.all_transactions.get(idx).map(|t| (i, t.clone()))
                    })
                    .collect();
                self.active_modal =
                    ActiveModal::TransactionSearch(TransactionSearchModal::new(transactions));
            }
            Action::OpenSimilarTransactions => {
                if let Some(transaction) = self.selected_transaction() {
                    let modal = SimilarTransactionsModal::new(transaction, &self.all_transactions);
                    if !modal.is_empty() {
                        self.active_modal = ActiveModal::SimilarTransactions(modal);
                    }
                }
            }
            Action::JumpToTransaction(idx) => {
                self.transactions_view.select(idx);
            }
            Action::NavigateToTransaction(id) => {
                self.push_navigation_state();
                self.active_modal = ActiveModal::None;
                if let Some(t) = self.all_transactions.iter().find(|t| t.id == id) {
                    let account_name = t.account_name.clone();
                    self.account_panel.select_account_by_name(&account_name);
                    self.update_filter();
                    if let Some(idx) = self.filtered_indices.iter().position(|&i| {
                        self.all_transactions.get(i).map_or(false, |t| t.id == id)
                    }) {
                        self.transactions_view.select(idx);
                    }
                    self.category_panel_open = false;
                    self.focus = Focus::Main;
                    self.view_mode = ViewMode::Transactions;
                }
            }
            Action::OpenCategorySearch => {
                if let Some(ref budget) = self.budget_view {
                    self.active_modal =
                        ActiveModal::CategorySearch(CategorySearchModal::new(&budget.items));
                }
            }
            Action::JumpToCategory(idx) => {
                if let Some(ref mut budget) = self.budget_view {
                    budget.table_state.select(Some(idx));
                    budget.center();
                }
                self.reset_category_panel();
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn handle_save_budget_start_date(&mut self, date: Option<String>) -> Result<()> {
        self.with_db(|conn| {
            save_budget_start_date(conn, date.as_deref())
        })?;
        self.budget_start_date = date.clone();
        if let Some(ref mut settings) = self.settings_view {
            settings.budget_start_date = date;
        }
        Ok(())
    }
}
