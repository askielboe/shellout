mod budget;
mod category;
mod navigation;
mod rename;
mod schedule;
mod search;

use color_eyre::Result;

use crate::action::{Action, UndoAction};
use crate::modals::{budget_help, keybindings_help};
use crate::write_queue::WriteOp;

use super::{ActiveModal, App, Focus, ViewMode};

impl App {
    pub(crate) fn handle_action(&mut self, action: Action) -> Result<bool> {
        match action {
            Action::Quit => return Ok(true),
            Action::Noop => {}

            Action::ClosePanel
            | Action::SwitchFocus
            | Action::SelectItem
            | Action::NavigateLeft
            | Action::NavigateRight
            | Action::FocusLeft
            | Action::FocusRight
            | Action::MoveDown
            | Action::MoveUp => {
                self.handle_navigation_action(action);
            }

            Action::ToggleArchive => self.handle_archive_action(),

            Action::OpenCategoryPicker
            | Action::OpenCategoryPickerBulk
            | Action::ApplyCategory(_)
            | Action::ApplyCategoryBulk(_)
            | Action::ToggleCleared
            | Action::ToggleClearedBulk
            | Action::ToggleNextMonth
            | Action::ToggleNextMonthBulk
            | Action::ToggleHideCleared
            | Action::OpenCategoryPickerForTransaction(_)
            | Action::ToggleClearedForTransaction(_)
            | Action::ToggleNextMonthForTransaction(_)
            | Action::ApproveSuggestion(_) => {
                self.handle_category_action(action);
            }

            Action::OpenHeaderEditor
            | Action::OpenCategoryEditor
            | Action::ConfirmDeleteHeader
            | Action::DeleteHeader
            | Action::ConfirmDeleteCategory
            | Action::OpenCategoryPickerForReassign(_)
            | Action::DeleteCategoryReassign(_, _)
            | Action::DeleteCategoryUnassign(_)
            | Action::OpenBudgetEditor
            | Action::OpenBulkBudgetPicker
            | Action::ApplyBulkBudget(_)
            | Action::SetBudget(_, _)
            | Action::ClearBudget(_)
            | Action::OpenTargetEditor
            | Action::SetTarget(_, _, _, _)
            | Action::DeleteTarget(_)
            | Action::ToggleHidden
            | Action::ToggleIgnored
            | Action::ToggleInflowCategory
            | Action::ToggleCategoryPanel
            | Action::ToggleFold
            | Action::GoToCurrentMonth
            | Action::ApproveCategoryTransactions => {
                self.handle_budget_action(action);
            }

            Action::OpenScheduleEditor
            | Action::OpenScheduleEditorFromSuggestion
            | Action::OpenScheduleEditorFromTransaction
            | Action::EditSchedule
            | Action::SaveSchedule
            | Action::ConfirmDeleteSchedule
            | Action::DeleteSchedule
            | Action::OpenTransactionMatcher
            | Action::MatchTransaction(_, _)
            | Action::IgnoreRecurringSuggestion(_) => {
                self.handle_schedule_action(action);
            }

            Action::OpenSimilarTransactions | Action::NavigateToTransaction(_) => {
                self.handle_search_action(action);
            }

            Action::OpenHelp => {
                self.active_modal = ActiveModal::ScrollableText(keybindings_help());
            }

            Action::OpenBudgetHelp => {
                self.active_modal = ActiveModal::ScrollableText(budget_help());
            }

            Action::SaveBudgetStartDate(date) => {
                self.handle_save_budget_start_date(date);
            }

            Action::SaveBufferTarget(value) => {
                self.handle_save_buffer_target(value);
            }

            Action::SaveSynciToken(value) => {
                self.handle_save_synci_token(value);
            }

            Action::OpenEditNote(_)
            | Action::SetNote(_, _)
            | Action::OpenRenameHeader(_)
            | Action::RenameHeader(_, _)
            | Action::OpenRenameCategory(_)
            | Action::RenameCategory(_, _)
            | Action::OpenRenamePayee(_)
            | Action::RenamePayee(_, _)
            | Action::OpenRenameSchedulePayee(_)
            | Action::RenameSchedulePayee(_, _) => {
                self.handle_rename_action(action);
            }

            Action::Undo => {
                self.execute_undo();
            }

            Action::Redo => {
                self.execute_redo();
            }

            Action::Repeat => {
                if let Some(last) = self.last_repeatable_action.clone() {
                    return self.handle_action(last);
                }
            }

            Action::JumpBack => {
                self.handle_jump_back();
            }

            Action::JumpForward => {
                self.handle_jump_forward();
            }

            Action::CycleTransactionSort(column) => {
                self.transactions_view.cycle_sort(column);
                self.refresh_transaction_sort();
            }

            Action::CycleScheduleSort(column) => {
                if let Some(ref mut schedule) = self.schedule_view {
                    schedule.cycle_sort(column);
                }
            }
        }
        Ok(false)
    }

    fn execute_undo(&mut self) {
        let Some(undo_action) = self.undo_stack.pop() else {
            return;
        };
        let redo_action = self.apply_undo_action(&undo_action);
        self.focus_undone_transaction(&undo_action);
        self.redo_stack.push(redo_action);
    }

    fn execute_redo(&mut self) {
        let Some(redo_action) = self.redo_stack.pop() else {
            return;
        };
        let undo_action = self.apply_undo_action(&redo_action);
        self.focus_undone_transaction(&redo_action);
        self.undo_stack.push(undo_action);
    }

    /// Moves the cursor onto the transaction an undo/redo just reverted, so the
    /// cursor advance done by the original categorize/approve is also undone and
    /// the reverted row is visible. No-op outside the main transaction list, for
    /// non-transaction actions (e.g. budget edits), or if the row is filtered out.
    fn focus_undone_transaction(&mut self, action: &UndoAction) {
        if self.view_mode != ViewMode::Transactions || self.focus != Focus::Main {
            return;
        }
        let Some(id) = Self::undone_transaction_id(action) else {
            return;
        };
        let Some(all_idx) = self.all_transactions.iter().position(|t| t.id == id) else {
            return;
        };
        if let Some(display_row) = self.display_row_for_all_idx(all_idx) {
            self.transactions_view.select_visible(display_row);
        }
    }

    /// The transaction id an undo action targets, if any. For a batch, the first
    /// transaction-affecting entry; `None` for non-transaction actions.
    fn undone_transaction_id(action: &UndoAction) -> Option<&str> {
        match action {
            UndoAction::SetCategory { transaction_id, .. }
            | UndoAction::SetCleared { transaction_id, .. }
            | UndoAction::SetNextMonth { transaction_id, .. }
            | UndoAction::SetNote { transaction_id, .. } => Some(transaction_id),
            UndoAction::Batch(actions) => actions.iter().find_map(Self::undone_transaction_id),
            UndoAction::SetBudget { .. } => None,
        }
    }

    fn apply_undo_action(&mut self, undo_action: &UndoAction) -> UndoAction {
        match undo_action {
            UndoAction::SetCategory {
                transaction_id,
                old_category,
            } => {
                let current = self
                    .all_transactions
                    .iter()
                    .find(|t| t.id == *transaction_id)
                    .map(|t| t.user_category.clone());
                let cat = old_category.as_deref().unwrap_or("");
                self.enqueue_write(WriteOp::UpdateUserCategory {
                    id: transaction_id.clone(),
                    category: cat.to_string(),
                });
                if let Some(tx) = self
                    .all_transactions
                    .iter_mut()
                    .find(|t| t.id == *transaction_id)
                {
                    tx.user_category = old_category.clone();
                }
                if let Some(ref mut budget) = self.budget_view {
                    budget.refresh(&self.all_transactions, &self.archived_account_names);
                }
                UndoAction::SetCategory {
                    transaction_id: transaction_id.clone(),
                    old_category: current.flatten(),
                }
            }
            UndoAction::SetCleared {
                transaction_id,
                old_cleared,
            } => {
                let current = self
                    .all_transactions
                    .iter()
                    .find(|t| t.id == *transaction_id)
                    .map(|t| t.cleared)
                    .unwrap_or(false);
                self.enqueue_write(WriteOp::SetCleared {
                    id: transaction_id.clone(),
                    cleared: *old_cleared,
                });
                if let Some(tx) = self
                    .all_transactions
                    .iter_mut()
                    .find(|t| t.id == *transaction_id)
                {
                    tx.cleared = *old_cleared;
                }
                UndoAction::SetCleared {
                    transaction_id: transaction_id.clone(),
                    old_cleared: current,
                }
            }
            UndoAction::SetNextMonth {
                transaction_id,
                old_next_month,
            } => {
                let current = self
                    .all_transactions
                    .iter()
                    .find(|t| t.id == *transaction_id)
                    .map(|t| t.next_month)
                    .unwrap_or(false);
                self.enqueue_write(WriteOp::SetNextMonth {
                    id: transaction_id.clone(),
                    next_month: *old_next_month,
                });
                if let Some(tx) = self
                    .all_transactions
                    .iter_mut()
                    .find(|t| t.id == *transaction_id)
                {
                    tx.next_month = *old_next_month;
                }
                UndoAction::SetNextMonth {
                    transaction_id: transaction_id.clone(),
                    old_next_month: current,
                }
            }
            UndoAction::SetNote {
                transaction_id,
                old_notes,
            } => {
                let current = self
                    .all_transactions
                    .iter()
                    .find(|t| t.id == *transaction_id)
                    .and_then(|t| t.notes.clone());
                self.enqueue_write(WriteOp::SetNote {
                    id: transaction_id.clone(),
                    notes: old_notes.clone(),
                });
                if let Some(tx) = self
                    .all_transactions
                    .iter_mut()
                    .find(|t| t.id == *transaction_id)
                {
                    tx.notes = old_notes.clone();
                }
                UndoAction::SetNote {
                    transaction_id: transaction_id.clone(),
                    old_notes: current,
                }
            }
            UndoAction::SetBudget {
                category,
                month,
                old_amount,
            } => {
                let current = self
                    .budget_view
                    .as_ref()
                    .and_then(|b| b.all_budgets.get(month))
                    .and_then(|m| m.get(category))
                    .copied();
                if let Some(amount) = old_amount {
                    self.enqueue_write(WriteOp::SaveBudget {
                        category: category.clone(),
                        month: month.clone(),
                        amount: *amount,
                    });
                    if let Some(ref mut budget) = self.budget_view {
                        budget
                            .all_budgets
                            .entry(month.clone())
                            .or_default()
                            .insert(category.clone(), *amount);
                    }
                } else {
                    self.enqueue_write(WriteOp::DeleteBudget {
                        category: category.clone(),
                        month: month.clone(),
                    });
                    if let Some(ref mut budget) = self.budget_view
                        && let Some(m) = budget.all_budgets.get_mut(month)
                    {
                        m.remove(category);
                    }
                }
                if let Some(ref mut budget) = self.budget_view {
                    budget.refresh(&self.all_transactions, &self.archived_account_names);
                }
                UndoAction::SetBudget {
                    category: category.clone(),
                    month: month.clone(),
                    old_amount: current,
                }
            }
            UndoAction::Batch(actions) => {
                let mut inverse_actions = Vec::new();
                for action in actions.iter().rev() {
                    inverse_actions.push(self.apply_undo_action(action));
                }
                inverse_actions.reverse();
                UndoAction::Batch(inverse_actions)
            }
        }
    }

    pub(crate) fn push_undo(&mut self, action: UndoAction) {
        self.redo_stack.clear();
        self.undo_stack.push(action);
    }

    fn handle_jump_back(&mut self) {
        let current = self.capture_navigation_snapshot();
        if let Some(snapshot) = self.navigation_history.back(current) {
            self.restore_navigation_snapshot(&snapshot);
        }
    }

    fn handle_jump_forward(&mut self) {
        let current = self.capture_navigation_snapshot();
        if let Some(snapshot) = self.navigation_history.forward(current) {
            self.restore_navigation_snapshot(&snapshot);
        }
    }

    pub(crate) fn load_categories_or_empty(&self) -> Vec<String> {
        self.derived_categories()
    }

    pub(crate) fn load_payees_or_empty(&self) -> Vec<String> {
        self.derived_payees()
    }
}
