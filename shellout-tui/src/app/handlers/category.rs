use crate::action::{Action, UndoAction};
use crate::modals::CategoryPickerModal;
use crate::models::Transaction;
use crate::status::StatusMessage;
use crate::write_queue::WriteOp;

use super::super::{ActiveModal, App, Focus};

enum ToggleField {
    Cleared,
    NextMonth,
}

impl App {
    fn toggle_field_db_and_undo(&mut self, id: &str, old_value: bool, field: ToggleField) {
        let new_value = !old_value;
        match field {
            ToggleField::Cleared => {
                self.push_undo(UndoAction::SetCleared {
                    transaction_id: id.to_string(),
                    old_cleared: old_value,
                });
                self.enqueue_write(WriteOp::SetCleared {
                    id: id.to_string(),
                    cleared: new_value,
                });
            }
            ToggleField::NextMonth => {
                self.push_undo(UndoAction::SetNextMonth {
                    transaction_id: id.to_string(),
                    old_next_month: old_value,
                });
                self.enqueue_write(WriteOp::SetNextMonth {
                    id: id.to_string(),
                    next_month: new_value,
                });
            }
        }
    }

    fn toggle_field_bulk(
        &mut self,
        field: ToggleField,
        get_field: fn(&Transaction) -> bool,
        set_field: fn(&mut Transaction, bool),
    ) {
        let selected_indices = self.get_selected_all_indices();
        if selected_indices.is_empty() {
            return;
        }

        let any_false = selected_indices
            .iter()
            .any(|&idx| !get_field(&self.all_transactions[idx]));
        let new_value = any_false;

        let undo_actions: Vec<UndoAction> = selected_indices
            .iter()
            .map(|&idx| {
                let t = &self.all_transactions[idx];
                match field {
                    ToggleField::Cleared => UndoAction::SetCleared {
                        transaction_id: t.id.clone(),
                        old_cleared: t.cleared,
                    },
                    ToggleField::NextMonth => UndoAction::SetNextMonth {
                        transaction_id: t.id.clone(),
                        old_next_month: t.next_month,
                    },
                }
            })
            .collect();
        self.push_undo(UndoAction::Batch(undo_actions));

        let ids: Vec<String> = selected_indices
            .iter()
            .map(|&idx| self.all_transactions[idx].id.clone())
            .collect();

        match field {
            ToggleField::Cleared => self.enqueue_write(WriteOp::SetClearedBulk {
                ids,
                cleared: new_value,
            }),
            ToggleField::NextMonth => self.enqueue_write(WriteOp::SetNextMonthBulk {
                ids,
                next_month: new_value,
            }),
        }

        for &idx in &selected_indices {
            set_field(&mut self.all_transactions[idx], new_value);
        }
    }

    pub(crate) fn handle_category_action(&mut self, action: Action) {
        match action {
            Action::OpenCategoryPicker => self.open_category_picker(None),
            Action::OpenCategoryPickerForTransaction(idx) => self.open_category_picker(Some(idx)),
            Action::OpenCategoryPickerBulk => {
                let categories = self.load_categories_or_empty();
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
            Action::ApplyCategory(category) => self.apply_category(&category),
            Action::ApplyCategoryBulk(category) => {
                let selected_indices = self.get_selected_all_indices();
                let count = selected_indices.len();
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
                    self.enqueue_write(WriteOp::UpdateUserCategoryBulk {
                        ids: ids.clone(),
                        category: category.clone(),
                    });
                    self.enqueue_write(WriteOp::SetClearedBulk { ids, cleared: true });
                    for &idx in &selected_indices {
                        self.all_transactions[idx].user_category = Some(category.clone());
                        self.all_transactions[idx].cleared = true;
                    }
                    self.set_status(StatusMessage::success(format!(
                        "{} categories updated",
                        count
                    )));
                }
                self.refresh_budget_view();
                self.active_modal = ActiveModal::None;
            }
            Action::ToggleCleared => self.toggle_cleared_selected(),
            Action::ToggleClearedForTransaction(idx) => self.toggle_cleared_for_index(idx),
            Action::ToggleClearedBulk => {
                let count = self.get_selected_all_indices().len();
                self.toggle_field_bulk(ToggleField::Cleared, |t| t.cleared, |t, v| t.cleared = v);
                if count > 0 {
                    self.set_status(StatusMessage::success(format!("{} approved", count)));
                }
                self.refresh_budget_view();
            }
            Action::ToggleNextMonth => self.toggle_next_month_selected(),
            Action::ToggleNextMonthForTransaction(idx) => self.toggle_next_month_for_index(idx),
            Action::ToggleNextMonthBulk => {
                let count = self.get_selected_all_indices().len();
                self.toggle_field_bulk(
                    ToggleField::NextMonth,
                    |t| t.next_month,
                    |t, v| t.next_month = v,
                );
                if count > 0 {
                    self.set_status(StatusMessage::success(format!(
                        "{} next month toggled",
                        count
                    )));
                }
                self.refresh_budget_view();
            }
            Action::ToggleHideCleared => {
                self.hide_cleared = !self.hide_cleared;
                self.update_filter();
            }
            _ => {}
        }
    }

    fn open_category_picker(&mut self, target_idx: Option<usize>) {
        let categories = self.load_categories_or_empty();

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
    }

    fn apply_category(&mut self, category: &str) {
        if let Some(idx) = self.category_picker_target_index.take() {
            self.apply_category_to_index(idx, category);
            self.sync_similar_transactions_modal(idx);
        } else if self.focus == Focus::CategoryPanel {
            self.apply_category_to_category_panel(category);
        } else {
            self.apply_category_to_selected(category);
        }
        self.active_modal = ActiveModal::None;
        self.set_status(StatusMessage::success("Category updated"));
    }

    fn apply_category_to_index(&mut self, idx: usize, category: &str) {
        let undo_data = self
            .all_transactions
            .get(idx)
            .map(|t| (t.id.clone(), t.user_category.clone()));
        if let Some((id, old_category)) = undo_data {
            self.push_undo(UndoAction::SetCategory {
                transaction_id: id.clone(),
                old_category,
            });
            self.enqueue_write(WriteOp::UpdateUserCategory {
                id: id.clone(),
                category: category.to_string(),
            });
            self.enqueue_write(WriteOp::SetCleared { id, cleared: true });
        }
        if let Some(transaction) = self.all_transactions.get_mut(idx) {
            transaction.user_category = Some(category.to_string());
            transaction.cleared = true;
        }
        self.refresh_budget_view();
    }

    fn refresh_budget_view(&mut self) {
        if let Some(ref mut budget) = self.budget_view {
            budget.refresh(&self.all_transactions, &self.archived_account_names);
        }
        self.reset_category_panel();
    }

    fn apply_category_to_category_panel(&mut self, category: &str) {
        let undo_data = self
            .category_panel_selected_transaction()
            .map(|t| (t.id.clone(), t.user_category.clone()));
        if let Some((id, old_category)) = undo_data {
            self.push_undo(UndoAction::SetCategory {
                transaction_id: id.clone(),
                old_category,
            });
            self.enqueue_write(WriteOp::UpdateUserCategory {
                id: id.clone(),
                category: category.to_string(),
            });
            self.enqueue_write(WriteOp::SetCleared { id, cleared: true });
        }
        if let Some(transaction) = self.category_panel_selected_transaction_mut() {
            transaction.user_category = Some(category.to_string());
            transaction.cleared = true;
        }
        self.refresh_budget_view();
    }

    fn apply_category_to_selected(&mut self, category: &str) {
        let undo_data = self
            .selected_transaction()
            .map(|t| (t.id.clone(), t.user_category.clone()));
        if let Some((id, old_category)) = undo_data {
            self.push_undo(UndoAction::SetCategory {
                transaction_id: id.clone(),
                old_category,
            });
            self.enqueue_write(WriteOp::UpdateUserCategory {
                id: id.clone(),
                category: category.to_string(),
            });
            self.enqueue_write(WriteOp::SetCleared { id, cleared: true });
        }
        if let Some(transaction) = self.selected_transaction_mut() {
            transaction.user_category = Some(category.to_string());
            transaction.cleared = true;
        }
        self.refresh_budget_view();
    }

    fn toggle_cleared_selected(&mut self) {
        if self.focus == Focus::CategoryPanel {
            self.toggle_cleared_category_panel();
            return;
        }
        let was_cleared = self.selected_transaction().map(|t| t.cleared);
        if let Some((id, old_cleared)) = self
            .selected_transaction()
            .map(|t| (t.id.clone(), t.cleared))
        {
            self.toggle_field_db_and_undo(&id, old_cleared, ToggleField::Cleared);
        }
        if let Some(transaction) = self.selected_transaction_mut() {
            transaction.cleared = !transaction.cleared;
        }
        self.refresh_budget_view();
        let msg = if was_cleared == Some(true) {
            "Unapproved"
        } else {
            "Approved"
        };
        self.set_status(StatusMessage::success(msg));
    }

    fn toggle_cleared_category_panel(&mut self) {
        let was_cleared = self
            .category_panel_selected_transaction()
            .map(|t| t.cleared);
        if let Some((id, old_cleared)) = self
            .category_panel_selected_transaction()
            .map(|t| (t.id.clone(), t.cleared))
        {
            self.toggle_field_db_and_undo(&id, old_cleared, ToggleField::Cleared);
        }
        if let Some(transaction) = self.category_panel_selected_transaction_mut() {
            transaction.cleared = !transaction.cleared;
        }
        self.refresh_budget_view();
        let msg = if was_cleared == Some(true) {
            "Unapproved"
        } else {
            "Approved"
        };
        self.set_status(StatusMessage::success(msg));
    }

    fn toggle_cleared_for_index(&mut self, idx: usize) {
        let was_cleared = self.all_transactions.get(idx).map(|t| t.cleared);
        if let Some((id, old_cleared)) = self
            .all_transactions
            .get(idx)
            .map(|t| (t.id.clone(), t.cleared))
        {
            self.toggle_field_db_and_undo(&id, old_cleared, ToggleField::Cleared);
        }
        if let Some(transaction) = self.all_transactions.get_mut(idx) {
            transaction.cleared = !transaction.cleared;
        }
        self.sync_similar_transactions_modal(idx);
        self.refresh_budget_view();
        let msg = if was_cleared == Some(true) {
            "Unapproved"
        } else {
            "Approved"
        };
        self.set_status(StatusMessage::success(msg));
    }

    fn toggle_next_month_selected(&mut self) {
        if self.focus == Focus::CategoryPanel {
            self.toggle_next_month_category_panel();
            return;
        }
        let was_next_month = self.selected_transaction().map(|t| t.next_month);
        if let Some((id, old_next_month)) = self
            .selected_transaction()
            .map(|t| (t.id.clone(), t.next_month))
        {
            self.toggle_field_db_and_undo(&id, old_next_month, ToggleField::NextMonth);
        }
        if let Some(transaction) = self.selected_transaction_mut() {
            transaction.next_month = !transaction.next_month;
        }
        self.refresh_budget_view();
        let msg = if was_next_month == Some(true) {
            "Next month off"
        } else {
            "Next month on"
        };
        self.set_status(StatusMessage::success(msg));
    }

    fn toggle_next_month_category_panel(&mut self) {
        let was_next_month = self
            .category_panel_selected_transaction()
            .map(|t| t.next_month);
        if let Some((id, old_next_month)) = self
            .category_panel_selected_transaction()
            .map(|t| (t.id.clone(), t.next_month))
        {
            self.toggle_field_db_and_undo(&id, old_next_month, ToggleField::NextMonth);
        }
        if let Some(transaction) = self.category_panel_selected_transaction_mut() {
            transaction.next_month = !transaction.next_month;
        }
        self.refresh_budget_view();
        let msg = if was_next_month == Some(true) {
            "Next month off"
        } else {
            "Next month on"
        };
        self.set_status(StatusMessage::success(msg));
    }

    fn toggle_next_month_for_index(&mut self, idx: usize) {
        let was_next_month = self.all_transactions.get(idx).map(|t| t.next_month);
        if let Some((id, old_next_month)) = self
            .all_transactions
            .get(idx)
            .map(|t| (t.id.clone(), t.next_month))
        {
            self.toggle_field_db_and_undo(&id, old_next_month, ToggleField::NextMonth);
        }
        if let Some(transaction) = self.all_transactions.get_mut(idx) {
            transaction.next_month = !transaction.next_month;
        }
        self.sync_similar_transactions_modal(idx);
        self.refresh_budget_view();
        let msg = if was_next_month == Some(true) {
            "Next month off"
        } else {
            "Next month on"
        };
        self.set_status(StatusMessage::success(msg));
    }

    pub(crate) fn sync_similar_transactions_modal(&mut self, idx: usize) {
        if let ActiveModal::SimilarTransactions(ref mut modal) = self.active_modal
            && let Some(t) = self.all_transactions.get(idx).cloned()
        {
            modal.update_transaction(idx, t);
        }
    }
}
