use color_eyre::Result;
use rusqlite::Connection;

use crate::action::Action;
use crate::db::{get_cleared_balance, get_reconciled_balance, reconcile_account};
use crate::modals::ReconciliationModal;
use crate::picker::AccountPicker;

use super::super::{ActiveModal, App};

impl App {
    pub(crate) fn handle_reconciliation_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::OpenReconciliation => {
                let accounts: Vec<String> = self
                    .account_panel
                    .active_accounts
                    .iter()
                    .map(|a| a.name.clone())
                    .collect();
                self.active_modal = ActiveModal::AccountPicker(AccountPicker::new(accounts));
            }
            Action::StartReconciliation(account_name) => {
                let conn = Connection::open(&self.db_path)?;
                let cleared_balance = get_cleared_balance(&conn, &account_name)?;
                let reconciled_balance = get_reconciled_balance(&conn, &account_name)?;
                self.active_modal = ActiveModal::Reconciliation(ReconciliationModal::new(
                    account_name,
                    cleared_balance,
                    reconciled_balance,
                ));
            }
            Action::FinishReconciliation => {
                if let ActiveModal::Reconciliation(ref state) = self.active_modal {
                    let conn = Connection::open(&self.db_path)?;
                    let count = reconcile_account(&conn, &state.account_name)?;
                    if count > 0 {
                        for t in &mut self.all_transactions {
                            if t.account_name == state.account_name && t.cleared && !t.reconciled {
                                t.reconciled = true;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
