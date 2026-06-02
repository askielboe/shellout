use crate::action::{Action, UndoAction};
use crate::modals::CategoryPickerModal;
use crate::models::Transaction;
use crate::status::StatusMessage;
use crate::write_queue::WriteOp;

use super::super::{ActiveModal, App, Focus, ViewMode};

#[derive(Clone, Copy)]
enum ToggleField {
    Cleared,
    NextMonth,
}

impl ToggleField {
    /// Status message shown when the field is turned on.
    fn on_msg(self) -> &'static str {
        match self {
            ToggleField::Cleared => "Approved",
            ToggleField::NextMonth => "Next month on",
        }
    }

    /// Status message shown when the field is turned off.
    fn off_msg(self) -> &'static str {
        match self {
            ToggleField::Cleared => "Unapproved",
            ToggleField::NextMonth => "Next month off",
        }
    }
}

impl App {
    /// Records the DB write + undo entry for flipping `field` on a single
    /// transaction, given its `(id, old_value)` if one is selected.
    fn apply_toggle_db(&mut self, info: &Option<(String, bool)>, field: ToggleField) {
        if let Some((id, old_value)) = info {
            self.toggle_field_db_and_undo(id, *old_value, field);
        }
    }

    /// Refreshes the budget view and shows the on/off status message after a toggle.
    fn finish_toggle(&mut self, was_set: Option<bool>, field: ToggleField) {
        self.refresh_budget_view();
        let msg = if was_set == Some(true) {
            field.off_msg()
        } else {
            field.on_msg()
        };
        self.set_status(StatusMessage::success(msg));
    }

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
                // Snapshot the selection *before* the picker replaces the
                // modal that owned it (e.g. SimilarTransactions).
                let indices = self.get_selected_all_indices();
                let categories = self.load_categories_or_empty();
                let first_tx = indices
                    .first()
                    .and_then(|&idx| self.all_transactions.get(idx));
                self.active_modal = ActiveModal::CategoryPicker(CategoryPickerModal::new_bulk(
                    categories,
                    first_tx,
                    &self.all_transactions,
                ));
                self.category_picker_bulk_indices = Some(indices);
            }
            Action::ApplyCategory(category) => self.apply_category(&category),
            Action::ApproveSuggestion(rank) => self.approve_suggestion(rank),
            Action::ApplyCategoryBulk(category) => {
                let selected_indices = self
                    .category_picker_bulk_indices
                    .take()
                    .unwrap_or_else(|| self.get_selected_all_indices());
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
                self.refresh_similar_transactions_modal();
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
                self.refresh_similar_transactions_modal();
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
            self.refresh_similar_transactions_modal();
        } else if self.focus == Focus::CategoryPanel {
            self.apply_category_to_category_panel(category);
        } else {
            self.apply_category_to_selected(category);
            self.select_next_uncategorized();
        }
        self.last_repeatable_action = Some(Action::ApplyCategory(category.to_string()));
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

    /// Applies the inline category suggestion at `rank` (0/1/2) to the selected
    /// transaction. No-op if nothing is selected, the transaction is already
    /// categorized, or there is no suggestion at that rank. Reuses the same
    /// suggester as the inline display and the same apply path as the picker.
    fn approve_suggestion(&mut self, rank: usize) {
        let Some(id) = self
            .selected_transaction()
            .filter(|t| t.display_category().is_empty())
            .map(|t| t.id.clone())
        else {
            return;
        };
        // Read the same cached suggestion the list displays — computed off the
        // UI thread by the background worker (see `app::suggestions`). A miss
        // means it isn't ready yet (the hint isn't shown either), so there is
        // nothing to approve; an out-of-range rank is likewise a no-op.
        let category = self
            .transactions_view
            .cached_suggestion(&id)
            .and_then(|cats| cats.get(rank).cloned());
        if let Some(category) = category {
            self.apply_category_to_selected(&category);
            self.last_repeatable_action = Some(Action::ApplyCategory(category.clone()));
            self.set_status(StatusMessage::success(format!("Applied: {category}")));
            self.select_next_uncategorized();
        }
    }

    /// Moves the selection to the next uncategorized transaction below the
    /// current one in display order. Called after categorizing a row in the main
    /// transaction list (inline `1`/`2`/`3` approve or the `c` picker) so the
    /// cursor advances to the next row needing a category.
    fn select_next_uncategorized(&mut self) {
        self.select_next_matching(|t| t.display_category().is_empty());
    }

    /// Moves the selection to the next transaction below the current one (in
    /// display order) for which `predicate` holds, scrolling it into view. No-op
    /// if there is none, or if focus isn't the main transaction list — so it
    /// never moves the cursor while a picker is targeting another context.
    fn select_next_matching(&mut self, predicate: impl Fn(&Transaction) -> bool) {
        if self.view_mode != ViewMode::Transactions || self.focus != Focus::Main {
            return;
        }
        let Some(current) = self.transactions_view.selected_index() else {
            return;
        };
        let count = self.transactions_view.item_count();
        for display_row in (current + 1)..count {
            let matches = self
                .transactions_view
                .sorted_index(display_row)
                .and_then(|filtered_pos| self.filtered_indices.get(filtered_pos))
                .map(|&idx| predicate(&self.all_transactions[idx]))
                .unwrap_or(false);
            if matches {
                self.transactions_view.select_visible(display_row);
                return;
            }
        }
    }

    fn toggle_cleared_selected(&mut self) {
        if self.focus == Focus::CategoryPanel {
            self.toggle_cleared_category_panel();
            return;
        }
        let info = self
            .selected_transaction()
            .map(|t| (t.id.clone(), t.cleared));
        let was = info.as_ref().map(|(_, v)| *v);
        self.apply_toggle_db(&info, ToggleField::Cleared);
        if let Some(transaction) = self.selected_transaction_mut() {
            transaction.cleared = !transaction.cleared;
        }
        self.finish_toggle(was, ToggleField::Cleared);
        // Advance only when we just approved (checked) a row, so a quick run of
        // Space marches down the unchecked rows; un-approving leaves the cursor.
        if was == Some(false) {
            self.select_next_matching(|t| !t.cleared);
        }
    }

    fn toggle_cleared_category_panel(&mut self) {
        let info = self
            .category_panel_selected_transaction()
            .map(|t| (t.id.clone(), t.cleared));
        let was = info.as_ref().map(|(_, v)| *v);
        self.apply_toggle_db(&info, ToggleField::Cleared);
        if let Some(transaction) = self.category_panel_selected_transaction_mut() {
            transaction.cleared = !transaction.cleared;
        }
        self.finish_toggle(was, ToggleField::Cleared);
    }

    fn toggle_cleared_for_index(&mut self, idx: usize) {
        let info = self
            .all_transactions
            .get(idx)
            .map(|t| (t.id.clone(), t.cleared));
        let was = info.as_ref().map(|(_, v)| *v);
        self.apply_toggle_db(&info, ToggleField::Cleared);
        if let Some(transaction) = self.all_transactions.get_mut(idx) {
            transaction.cleared = !transaction.cleared;
        }
        self.refresh_similar_transactions_modal();
        self.finish_toggle(was, ToggleField::Cleared);
    }

    fn toggle_next_month_selected(&mut self) {
        if self.focus == Focus::CategoryPanel {
            self.toggle_next_month_category_panel();
            return;
        }
        let info = self
            .selected_transaction()
            .map(|t| (t.id.clone(), t.next_month));
        let was = info.as_ref().map(|(_, v)| *v);
        self.apply_toggle_db(&info, ToggleField::NextMonth);
        if let Some(transaction) = self.selected_transaction_mut() {
            transaction.next_month = !transaction.next_month;
        }
        self.finish_toggle(was, ToggleField::NextMonth);
    }

    fn toggle_next_month_category_panel(&mut self) {
        let info = self
            .category_panel_selected_transaction()
            .map(|t| (t.id.clone(), t.next_month));
        let was = info.as_ref().map(|(_, v)| *v);
        self.apply_toggle_db(&info, ToggleField::NextMonth);
        if let Some(transaction) = self.category_panel_selected_transaction_mut() {
            transaction.next_month = !transaction.next_month;
        }
        self.finish_toggle(was, ToggleField::NextMonth);
    }

    fn toggle_next_month_for_index(&mut self, idx: usize) {
        let info = self
            .all_transactions
            .get(idx)
            .map(|t| (t.id.clone(), t.next_month));
        let was = info.as_ref().map(|(_, v)| *v);
        self.apply_toggle_db(&info, ToggleField::NextMonth);
        if let Some(transaction) = self.all_transactions.get_mut(idx) {
            transaction.next_month = !transaction.next_month;
        }
        self.refresh_similar_transactions_modal();
        self.finish_toggle(was, ToggleField::NextMonth);
    }

    pub(crate) fn refresh_similar_transactions_modal(&mut self) {
        if let ActiveModal::SimilarTransactions(ref mut modal) = self.active_modal {
            modal.refresh_from(&self.all_transactions);
        }
    }
}
