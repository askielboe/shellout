mod budget;
mod category;
mod navigation;
mod reconciliation;
mod rename;
mod schedule;
mod search;

use color_eyre::Result;
use rusqlite::Connection;

use crate::action::{Action, UndoAction};
use crate::db::{
    delete_budget, load_categories, load_payees, save_budget, set_transaction_cleared,
    set_transaction_next_month, update_user_category,
};
use crate::modals::{budget_help, keybindings_help};

use super::{ActiveModal, App};

impl App {
    pub(crate) fn handle_action(&mut self, action: Action) -> Result<bool> {
        match action {
            Action::Quit => return Ok(true),
            Action::Noop => {}

            Action::TogglePanel
            | Action::ClosePanel
            | Action::SwitchFocus
            | Action::SelectItem
            | Action::NavigateLeft
            | Action::NavigateRight
            | Action::FocusLeft
            | Action::FocusRight
            | Action::MoveDown
            | Action::MoveUp => {
                self.handle_navigation_action(action)?;
            }

            Action::ToggleArchive => self.handle_archive_action()?,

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
            | Action::ToggleNextMonthForTransaction(_) => {
                self.handle_category_action(action)?;
            }

            Action::OpenReconciliation
            | Action::StartReconciliation(_)
            | Action::FinishReconciliation => {
                self.handle_reconciliation_action(action)?;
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
            | Action::SetTarget(_, _, _)
            | Action::DeleteTarget(_)
            | Action::ToggleHidden
            | Action::ToggleIgnored
            | Action::ToggleRollover
            | Action::ToggleCategoryPanel
            | Action::ToggleFold
            | Action::GoToCurrentMonth => {
                self.handle_budget_action(action)?;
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
                self.handle_schedule_action(action)?;
            }

            Action::OpenTransactionSearch
            | Action::OpenSimilarTransactions
            | Action::JumpToTransaction(_)
            | Action::NavigateToTransaction(_)
            | Action::OpenCategorySearch
            | Action::JumpToCategory(_) => {
                self.handle_search_action(action)?;
            }

            Action::OpenHelp => {
                self.active_modal = ActiveModal::ScrollableText(keybindings_help());
            }

            Action::OpenBudgetHelp => {
                self.active_modal = ActiveModal::ScrollableText(budget_help());
            }

            Action::SaveBudgetStartDate(date) => {
                self.handle_save_budget_start_date(date)?;
            }

            Action::SaveSyncSetting(key, value) => {
                self.handle_save_sync_setting(key, value)?;
            }

            Action::OpenRenameHeader(_)
            | Action::RenameHeader(_, _)
            | Action::OpenRenameCategory(_)
            | Action::RenameCategory(_, _)
            | Action::OpenRenamePayee(_)
            | Action::RenamePayee(_, _)
            | Action::OpenRenameSchedulePayee(_)
            | Action::RenameSchedulePayee(_, _) => {
                self.handle_rename_action(action)?;
            }

            Action::Undo => {
                self.execute_undo()?;
            }

            Action::Redo => {
                self.execute_redo()?;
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

    fn execute_undo(&mut self) -> Result<()> {
        let Some(undo_action) = self.undo_stack.pop() else {
            return Ok(());
        };
        let redo_action = self.apply_undo_action(&undo_action)?;
        self.redo_stack.push(redo_action);
        Ok(())
    }

    fn execute_redo(&mut self) -> Result<()> {
        let Some(redo_action) = self.redo_stack.pop() else {
            return Ok(());
        };
        let undo_action = self.apply_undo_action(&redo_action)?;
        self.undo_stack.push(undo_action);
        Ok(())
    }

    fn apply_undo_action(&mut self, undo_action: &UndoAction) -> Result<UndoAction> {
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
                let conn = Connection::open(&self.db_path)?;
                let cat = old_category.as_deref().unwrap_or("");
                update_user_category(&conn, transaction_id, cat)?;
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
                Ok(UndoAction::SetCategory {
                    transaction_id: transaction_id.clone(),
                    old_category: current.flatten(),
                })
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
                let conn = Connection::open(&self.db_path)?;
                set_transaction_cleared(&conn, transaction_id, *old_cleared)?;
                if let Some(tx) = self
                    .all_transactions
                    .iter_mut()
                    .find(|t| t.id == *transaction_id)
                {
                    tx.cleared = *old_cleared;
                }
                Ok(UndoAction::SetCleared {
                    transaction_id: transaction_id.clone(),
                    old_cleared: current,
                })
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
                let conn = Connection::open(&self.db_path)?;
                set_transaction_next_month(&conn, transaction_id, *old_next_month)?;
                if let Some(tx) = self
                    .all_transactions
                    .iter_mut()
                    .find(|t| t.id == *transaction_id)
                {
                    tx.next_month = *old_next_month;
                }
                Ok(UndoAction::SetNextMonth {
                    transaction_id: transaction_id.clone(),
                    old_next_month: current,
                })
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
                let conn = Connection::open(&self.db_path)?;
                if let Some(amount) = old_amount {
                    save_budget(&conn, category, month, *amount)?;
                    if let Some(ref mut budget) = self.budget_view {
                        budget
                            .all_budgets
                            .entry(month.clone())
                            .or_default()
                            .insert(category.clone(), *amount);
                    }
                } else {
                    delete_budget(&conn, category, month)?;
                    if let Some(ref mut budget) = self.budget_view
                        && let Some(m) = budget.all_budgets.get_mut(month)
                    {
                        m.remove(category);
                    }
                }
                if let Some(ref mut budget) = self.budget_view {
                    budget.refresh(&self.all_transactions, &self.archived_account_names);
                }
                Ok(UndoAction::SetBudget {
                    category: category.clone(),
                    month: month.clone(),
                    old_amount: current,
                })
            }
            UndoAction::Batch(actions) => {
                let mut inverse_actions = Vec::new();
                for action in actions.iter().rev() {
                    inverse_actions.push(self.apply_undo_action(action)?);
                }
                inverse_actions.reverse();
                Ok(UndoAction::Batch(inverse_actions))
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
        Connection::open(&self.db_path)
            .ok()
            .and_then(|conn| load_categories(&conn).ok())
            .unwrap_or_default()
    }

    pub(crate) fn load_payees_or_empty(&self) -> Vec<String> {
        Connection::open(&self.db_path)
            .ok()
            .and_then(|conn| load_payees(&conn).ok())
            .unwrap_or_default()
    }
}
