use color_eyre::Result;

use crate::action::Action;
use crate::modals::SimilarTransactionsModal;

use super::super::{ActiveModal, App, Focus, ViewMode};

impl App {
    pub(crate) fn handle_search_action(&mut self, action: Action) -> Result<()> {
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
        Ok(())
    }

    pub(crate) fn handle_save_budget_start_date(&mut self, date: Option<String>) -> Result<()> {
        self.repo.save_budget_start_date(date.as_deref())?;
        self.budget_start_date = date.clone();
        if let Some(ref mut settings) = self.settings_view {
            settings.budget_start_date = date;
        }
        Ok(())
    }

    pub(crate) fn handle_save_buffer_target(&mut self, value: Option<String>) -> Result<()> {
        self.repo.save_buffer_target(value.as_deref())?;
        self.buffer_target = value
            .as_deref()
            .and_then(|v| v.parse::<rust_decimal::Decimal>().ok());
        if let Some(ref mut settings) = self.settings_view {
            settings.buffer_target = value;
        }
        if let Some(ref mut budget) = self.budget_view {
            budget.buffer_target = self.buffer_target;
        }
        Ok(())
    }

    pub(crate) fn handle_save_sync_setting(
        &mut self,
        key: String,
        value: Option<String>,
    ) -> Result<()> {
        self.repo.save_sync_setting(&key, value.as_deref())?;

        if let Some(ref mut settings) = self.settings_view {
            match key.as_str() {
                "username" => settings.sync_username = value.clone(),
                "password" => settings.sync_password = value.clone(),
                _ => {}
            }
        }

        self.rebuild_sync_config();
        Ok(())
    }

    fn rebuild_sync_config(&mut self) {
        use crate::sync::SyncConfig;

        if let Some(ref settings) = self.settings_view {
            match (&settings.sync_username, &settings.sync_password) {
                (Some(user), Some(pass)) if !user.is_empty() && !pass.is_empty() => {
                    self.sync_config = Some(SyncConfig {
                        username: user.clone(),
                        password: pass.clone(),
                    });
                }
                _ => {
                    self.sync_config = None;
                }
            }
        }
    }
}
