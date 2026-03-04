use crate::action::Action;
use crate::modals::SimilarTransactionsModal;
use crate::write_queue::WriteOp;

use super::super::{ActiveModal, App, Focus, ViewMode};

impl App {
    pub(crate) fn handle_search_action(&mut self, action: Action) {
        match action {
            Action::OpenSimilarTransactions => {
                if let Some(transaction) = self.selected_transaction() {
                    let modal = SimilarTransactionsModal::new(transaction, &self.all_transactions);
                    if !modal.is_empty() {
                        self.active_modal = ActiveModal::SimilarTransactions(Box::new(modal));
                    }
                }
            }
            Action::NavigateToTransaction(id) => {
                self.push_navigation_state();
                self.active_modal = ActiveModal::None;
                if let Some(t) = self.all_transactions.iter().find(|t| t.id == id) {
                    let account_name = t.account_name.clone();
                    self.account_panel.select_account_by_name(&account_name);
                    self.update_filter();
                    if let Some(idx) = self
                        .filtered_indices
                        .iter()
                        .position(|&i| self.all_transactions.get(i).is_some_and(|t| t.id == id))
                    {
                        self.transactions_view.select(idx);
                    }
                    self.category_panel_open = false;
                    self.focus = Focus::Main;
                    self.view_mode = ViewMode::Transactions;
                }
            }
            _ => {}
        }
    }

    pub(crate) fn handle_save_budget_start_date(&mut self, date: Option<String>) {
        self.enqueue_write(WriteOp::SaveBudgetStartDate { date: date.clone() });
        self.budget_start_date = date.clone();
        if let Some(ref mut settings) = self.settings_view {
            settings.budget_start_date = date;
        }
    }

    pub(crate) fn handle_save_buffer_target(&mut self, value: Option<String>) {
        self.enqueue_write(WriteOp::SaveBufferTarget {
            value: value.clone(),
        });
        self.buffer_target = value
            .as_deref()
            .and_then(|v| v.parse::<rust_decimal::Decimal>().ok());
        if let Some(ref mut settings) = self.settings_view {
            settings.buffer_target = value;
        }
        if let Some(ref mut budget) = self.budget_view {
            budget.buffer_target = self.buffer_target;
        }
    }

    pub(crate) fn handle_save_server_setting(&mut self, key: String, value: Option<String>) {
        // Server settings are local-only (TOML config), keep synchronous
        if let Err(e) = self.repo.save_server_setting(&key, value.as_deref()) {
            self.notify_error("Save server setting", e);
        }

        if let Some(ref mut settings) = self.settings_view {
            match key.as_str() {
                "url" => settings.server_url = value.clone(),
                "api_key" => settings.server_api_key = value.clone(),
                _ => {}
            }
        }
    }
}
