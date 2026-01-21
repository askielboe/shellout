use color_eyre::Result;
use rusqlite::Connection;

use crate::action::{Action, UndoAction};
use crate::db::{
    load_categories, set_transaction_cleared, set_transaction_next_month,
    set_transactions_cleared_bulk, set_transactions_next_month_bulk, update_user_category,
    update_user_category_bulk,
};
use crate::modals::CategoryPickerModal;

use super::super::{ActiveModal, App, Focus};

impl App {
    pub(crate) fn handle_category_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::OpenCategoryPicker => self.open_category_picker(None)?,
            Action::OpenCategoryPickerForTransaction(idx) => {
                self.open_category_picker(Some(idx))?
            }
            Action::OpenCategoryPickerBulk => {
                let conn = Connection::open(&self.db_path)?;
                let categories = load_categories(&conn)?;
                let first_tx = if self.focus == Focus::CategoryPanel {
                    self.category_panel_selected_transaction()
                } else {
                    self.selected_transaction()
                };
                self.active_modal = ActiveModal::CategoryPicker(CategoryPickerModal::new_bulk(
                    categories,
                    first_tx,
                    &self.all_transactions,
                ));
            }
            Action::ApplyCategory(category) => self.apply_category(&category)?,
            Action::ApplyCategoryBulk(category) => {
                let selected_indices = self.get_selected_all_indices();
                if !selected_indices.is_empty() {
                    let undo_actions: Vec<UndoAction> = selected_indices
                        .iter()
                        .map(|&idx| UndoAction::SetCategory {
                            transaction_id: self.all_transactions[idx].id.clone(),
                            old_category: self.all_transactions[idx].user_category.clone(),
                        })
                        .collect();
                    self.push_undo(UndoAction::Batch(undo_actions));

                    let ids: Vec<String> = selected_indices
                        .iter()
                        .map(|&idx| self.all_transactions[idx].id.clone())
                        .collect();
                    let id_refs: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
                    let conn = Connection::open(&self.db_path)?;
                    update_user_category_bulk(&conn, &id_refs, &category)?;
                    for &idx in &selected_indices {
                        self.all_transactions[idx].user_category = Some(category.clone());
                    }
                }
                self.active_modal = ActiveModal::None;
            }
            Action::ToggleCleared => self.toggle_cleared_selected()?,
            Action::ToggleClearedForTransaction(idx) => self.toggle_cleared_for_index(idx)?,
            Action::ToggleClearedBulk => {
                let selected_indices = self.get_selected_all_indices();
                let any_uncleared = selected_indices.iter().any(|&idx| {
                    !self.all_transactions[idx].cleared && !self.all_transactions[idx].reconciled
                });
                let new_cleared = any_uncleared;

                let undo_actions: Vec<UndoAction> = selected_indices
                    .iter()
                    .filter(|&&idx| !self.all_transactions[idx].reconciled)
                    .map(|&idx| UndoAction::SetCleared {
                        transaction_id: self.all_transactions[idx].id.clone(),
                        old_cleared: self.all_transactions[idx].cleared,
                    })
                    .collect();
                if !undo_actions.is_empty() {
                    self.push_undo(UndoAction::Batch(undo_actions));
                }

                let ids: Vec<String> = selected_indices
                    .iter()
                    .filter(|&&idx| !self.all_transactions[idx].reconciled)
                    .map(|&idx| self.all_transactions[idx].id.clone())
                    .collect();

                if !ids.is_empty() {
                    let id_refs: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
                    let conn = Connection::open(&self.db_path)?;
                    set_transactions_cleared_bulk(&conn, &id_refs, new_cleared)?;
                    for &idx in &selected_indices {
                        if !self.all_transactions[idx].reconciled {
                            self.all_transactions[idx].cleared = new_cleared;
                        }
                    }
                }
            }
            Action::ToggleNextMonth => self.toggle_next_month_selected()?,
            Action::ToggleNextMonthForTransaction(idx) => self.toggle_next_month_for_index(idx)?,
            Action::ToggleNextMonthBulk => {
                let selected_indices = self.get_selected_all_indices();
                let any_not_next = selected_indices
                    .iter()
                    .any(|&idx| !self.all_transactions[idx].next_month);
                let new_next_month = any_not_next;

                let undo_actions: Vec<UndoAction> = selected_indices
                    .iter()
                    .map(|&idx| UndoAction::SetNextMonth {
                        transaction_id: self.all_transactions[idx].id.clone(),
                        old_next_month: self.all_transactions[idx].next_month,
                    })
                    .collect();
                if !undo_actions.is_empty() {
                    self.push_undo(UndoAction::Batch(undo_actions));
                }

                let ids: Vec<String> = selected_indices
                    .iter()
                    .map(|&idx| self.all_transactions[idx].id.clone())
                    .collect();

                if !ids.is_empty() {
                    let id_refs: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
                    let conn = Connection::open(&self.db_path)?;
                    set_transactions_next_month_bulk(&conn, &id_refs, new_next_month)?;
                    for &idx in &selected_indices {
                        self.all_transactions[idx].next_month = new_next_month;
                    }
                }
            }
            Action::ToggleHideCleared => {
                self.hide_cleared = !self.hide_cleared;
                self.update_filter();
            }
            _ => {}
        }
        Ok(())
    }

    fn open_category_picker(&mut self, target_idx: Option<usize>) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        let categories = load_categories(&conn)?;

        let current_tx = match target_idx {
            Some(idx) => self.all_transactions.get(idx).cloned(),
            None if self.focus == Focus::CategoryPanel => {
                self.category_panel_selected_transaction().cloned()
            }
            None => self.selected_transaction().cloned(),
        };

        self.category_picker_target_index = target_idx;
        self.active_modal = ActiveModal::CategoryPicker(CategoryPickerModal::new(
            categories,
            current_tx.as_ref(),
            &self.all_transactions,
        ));
        Ok(())
    }

    fn apply_category(&mut self, category: &str) -> Result<()> {
        if let Some(idx) = self.category_picker_target_index.take() {
            self.apply_category_to_index(idx, category)?;
            self.sync_similar_transactions_modal(idx);
        } else if self.focus == Focus::CategoryPanel {
            self.apply_category_to_category_panel(category)?;
        } else {
            self.apply_category_to_selected(category)?;
        }
        self.active_modal = ActiveModal::None;
        Ok(())
    }

    fn apply_category_to_index(&mut self, idx: usize, category: &str) -> Result<()> {
        let undo_data = self
            .all_transactions
            .get(idx)
            .map(|t| (t.id.clone(), t.user_category.clone()));
        if let Some((id, old_category)) = undo_data {
            self.push_undo(UndoAction::SetCategory {
                transaction_id: id.clone(),
                old_category,
            });
            let conn = Connection::open(&self.db_path)?;
            update_user_category(&conn, &id, category)?;
        }
        if let Some(transaction) = self.all_transactions.get_mut(idx) {
            transaction.user_category = Some(category.to_string());
        }
        Ok(())
    }

    fn apply_category_to_category_panel(&mut self, category: &str) -> Result<()> {
        let undo_data = self
            .category_panel_selected_transaction()
            .map(|t| (t.id.clone(), t.user_category.clone()));
        if let Some((id, old_category)) = undo_data {
            self.push_undo(UndoAction::SetCategory {
                transaction_id: id.clone(),
                old_category,
            });
            let conn = Connection::open(&self.db_path)?;
            update_user_category(&conn, &id, category)?;
        }
        if let Some(transaction) = self.category_panel_selected_transaction_mut() {
            transaction.user_category = Some(category.to_string());
        }
        if let Some(ref mut budget) = self.budget_view {
            budget.refresh(&self.all_transactions, &self.archived_account_names);
        }
        Ok(())
    }

    fn apply_category_to_selected(&mut self, category: &str) -> Result<()> {
        let undo_data = self
            .selected_transaction()
            .map(|t| (t.id.clone(), t.user_category.clone()));
        if let Some((id, old_category)) = undo_data {
            self.push_undo(UndoAction::SetCategory {
                transaction_id: id.clone(),
                old_category,
            });
            let conn = Connection::open(&self.db_path)?;
            update_user_category(&conn, &id, category)?;
        }
        if let Some(transaction) = self.selected_transaction_mut() {
            transaction.user_category = Some(category.to_string());
        }
        Ok(())
    }

    fn toggle_cleared_selected(&mut self) -> Result<()> {
        if self.focus == Focus::CategoryPanel {
            return self.toggle_cleared_category_panel();
        }
        let undo_data = self
            .selected_transaction()
            .filter(|t| !t.reconciled)
            .map(|t| (t.id.clone(), t.cleared));
        if let Some((id, old_cleared)) = undo_data {
            self.push_undo(UndoAction::SetCleared {
                transaction_id: id.clone(),
                old_cleared,
            });
            let new_cleared = !old_cleared;
            let conn = Connection::open(&self.db_path)?;
            set_transaction_cleared(&conn, &id, new_cleared)?;
        }
        if let Some(transaction) = self.selected_transaction_mut() {
            if !transaction.reconciled {
                transaction.cleared = !transaction.cleared;
            }
        }
        Ok(())
    }

    fn toggle_cleared_category_panel(&mut self) -> Result<()> {
        let undo_data = self
            .category_panel_selected_transaction()
            .filter(|t| !t.reconciled)
            .map(|t| (t.id.clone(), t.cleared));
        if let Some((id, old_cleared)) = undo_data {
            self.push_undo(UndoAction::SetCleared {
                transaction_id: id.clone(),
                old_cleared,
            });
            let new_cleared = !old_cleared;
            let conn = Connection::open(&self.db_path)?;
            set_transaction_cleared(&conn, &id, new_cleared)?;
        }
        if let Some(transaction) = self.category_panel_selected_transaction_mut() {
            if !transaction.reconciled {
                transaction.cleared = !transaction.cleared;
            }
        }
        if let Some(ref mut budget) = self.budget_view {
            budget.refresh(&self.all_transactions, &self.archived_account_names);
        }
        Ok(())
    }

    fn toggle_cleared_for_index(&mut self, idx: usize) -> Result<()> {
        let undo_data = self
            .all_transactions
            .get(idx)
            .filter(|t| !t.reconciled)
            .map(|t| (t.id.clone(), t.cleared));
        if let Some((id, old_cleared)) = undo_data {
            self.push_undo(UndoAction::SetCleared {
                transaction_id: id.clone(),
                old_cleared,
            });
            let new_cleared = !old_cleared;
            let conn = Connection::open(&self.db_path)?;
            set_transaction_cleared(&conn, &id, new_cleared)?;
        }
        if let Some(transaction) = self.all_transactions.get_mut(idx) {
            if !transaction.reconciled {
                transaction.cleared = !transaction.cleared;
            }
        }
        self.sync_similar_transactions_modal(idx);
        Ok(())
    }

    fn toggle_next_month_selected(&mut self) -> Result<()> {
        if self.focus == Focus::CategoryPanel {
            return self.toggle_next_month_category_panel();
        }
        let undo_data = self
            .selected_transaction()
            .map(|t| (t.id.clone(), t.next_month));
        if let Some((id, old_next_month)) = undo_data {
            self.push_undo(UndoAction::SetNextMonth {
                transaction_id: id.clone(),
                old_next_month,
            });
            let new_next_month = !old_next_month;
            let conn = Connection::open(&self.db_path)?;
            set_transaction_next_month(&conn, &id, new_next_month)?;
        }
        if let Some(transaction) = self.selected_transaction_mut() {
            transaction.next_month = !transaction.next_month;
        }
        Ok(())
    }

    fn toggle_next_month_category_panel(&mut self) -> Result<()> {
        let undo_data = self
            .category_panel_selected_transaction()
            .map(|t| (t.id.clone(), t.next_month));
        if let Some((id, old_next_month)) = undo_data {
            self.push_undo(UndoAction::SetNextMonth {
                transaction_id: id.clone(),
                old_next_month,
            });
            let new_next_month = !old_next_month;
            let conn = Connection::open(&self.db_path)?;
            set_transaction_next_month(&conn, &id, new_next_month)?;
        }
        if let Some(transaction) = self.category_panel_selected_transaction_mut() {
            transaction.next_month = !transaction.next_month;
        }
        if let Some(ref mut budget) = self.budget_view {
            budget.refresh(&self.all_transactions, &self.archived_account_names);
        }
        Ok(())
    }

    fn toggle_next_month_for_index(&mut self, idx: usize) -> Result<()> {
        let undo_data = self
            .all_transactions
            .get(idx)
            .map(|t| (t.id.clone(), t.next_month));
        if let Some((id, old_next_month)) = undo_data {
            self.push_undo(UndoAction::SetNextMonth {
                transaction_id: id.clone(),
                old_next_month,
            });
            let new_next_month = !old_next_month;
            let conn = Connection::open(&self.db_path)?;
            set_transaction_next_month(&conn, &id, new_next_month)?;
        }
        if let Some(transaction) = self.all_transactions.get_mut(idx) {
            transaction.next_month = !transaction.next_month;
        }
        self.sync_similar_transactions_modal(idx);
        Ok(())
    }

    pub(crate) fn sync_similar_transactions_modal(&mut self, idx: usize) {
        if let ActiveModal::SimilarTransactions(ref mut modal) = self.active_modal {
            if let Some(t) = self.all_transactions.get(idx).cloned() {
                modal.update_transaction(idx, t);
            }
        }
    }
}
