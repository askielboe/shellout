use color_eyre::Result;
use rusqlite::Connection;

use crate::action::{Action, UndoAction};
use crate::components::budget::DEFAULT_VISIBLE_MONTHS;
use crate::db::{
    archive_account, delete_budget, delete_category_target, delete_scheduled_transaction, get_candidate_transactions,
    get_cleared_balance, get_reconciled_balance, ignore_recurring_suggestion, load_categories,
    load_scheduled_transactions, reassign_category, reconcile_account, rename_category, rename_payee,
    rename_schedule_payee, save_account_order, save_budget, save_budget_start_date, save_category_target,
    save_schedule_match, save_scheduled_transaction, set_transaction_cleared, set_transaction_next_month,
    set_transactions_cleared_bulk, set_transactions_next_month_bulk, unarchive_account, unassign_category,
    update_schedule_next_date, update_user_category, update_user_category_bulk,
};
use crate::modals::{
    BudgetEditorModal, BulkBudgetPickerModal, CategoryDeletePickerModal, CategoryPickerModal,
    CategorySearchModal, ConfirmModal, HelpModal, ReconciliationModal, ScheduleEditorModal,
    SimilarTransactionsModal, TargetEditorModal, TextEditorKind, TextEditorModal,
    TransactionMatcherModal, TransactionSearchModal,
};
use crate::picker::AccountPicker;
use crate::utils::calculate_category_stats;

use super::{ActiveModal, App, Focus, ViewMode};

impl App {
    pub(crate) fn handle_action(&mut self, action: Action) -> Result<bool> {
        match action {
            Action::Quit => return Ok(true),
            Action::Noop => {}

            Action::TogglePanel | Action::ClosePanel | Action::SwitchFocus | Action::SelectItem
            | Action::NavigateLeft | Action::NavigateRight | Action::FocusLeft | Action::FocusRight
            | Action::MoveDown | Action::MoveUp => {
                self.handle_navigation_action(action)?;
            }

            Action::ToggleArchive => self.handle_archive_action()?,

            Action::OpenCategoryPicker | Action::OpenCategoryPickerBulk | Action::ApplyCategory(_)
            | Action::ApplyCategoryBulk(_) | Action::ToggleCleared | Action::ToggleClearedBulk
            | Action::ToggleNextMonth | Action::ToggleNextMonthBulk | Action::ToggleHideCleared
            | Action::OpenCategoryPickerForTransaction(_) | Action::ToggleClearedForTransaction(_)
            | Action::ToggleNextMonthForTransaction(_) => {
                self.handle_category_action(action)?;
            }

            Action::OpenReconciliation | Action::StartReconciliation(_) | Action::FinishReconciliation => {
                self.handle_reconciliation_action(action)?;
            }

            Action::OpenHeaderEditor | Action::OpenCategoryEditor | Action::ConfirmDeleteHeader
            | Action::DeleteHeader | Action::ConfirmDeleteCategory
            | Action::OpenCategoryPickerForReassign(_) | Action::DeleteCategoryReassign(_, _)
            | Action::DeleteCategoryUnassign(_) | Action::OpenBudgetEditor | Action::OpenBulkBudgetPicker
            | Action::ApplyBulkBudget(_)
            | Action::SetBudget(_, _) | Action::ClearBudget(_) | Action::OpenTargetEditor | Action::SetTarget(_, _, _)
            | Action::DeleteTarget(_) | Action::ToggleHidden | Action::ToggleIgnored | Action::ToggleRollover
            | Action::ToggleCategoryPanel | Action::ToggleFold | Action::GoToCurrentMonth => {
                self.handle_budget_action(action)?;
            }

            Action::OpenScheduleEditor | Action::OpenScheduleEditorFromSuggestion
            | Action::EditSchedule | Action::SaveSchedule | Action::ConfirmDeleteSchedule
            | Action::DeleteSchedule | Action::OpenTransactionMatcher | Action::MatchTransaction(_, _)
            | Action::IgnoreRecurringSuggestion(_) => {
                self.handle_schedule_action(action)?;
            }

            Action::OpenTransactionSearch | Action::OpenSimilarTransactions
            | Action::JumpToTransaction(_) | Action::NavigateToTransaction(_)
            | Action::OpenCategorySearch | Action::JumpToCategory(_) => {
                self.handle_search_action(action)?;
            }

            Action::OpenHelp => {
                self.active_modal = ActiveModal::Help(HelpModal::new());
            }

            Action::SaveBudgetStartDate(date) => {
                self.handle_save_budget_start_date(date)?;
            }

            Action::OpenRenameHeader(_) | Action::RenameHeader(_, _)
            | Action::OpenRenameCategory(_) | Action::RenameCategory(_, _)
            | Action::OpenRenamePayee(_) | Action::RenamePayee(_, _)
            | Action::OpenRenameSchedulePayee(_) | Action::RenameSchedulePayee(_, _) => {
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
            UndoAction::SetCategory { transaction_id, old_category } => {
                let current = self.all_transactions.iter()
                    .find(|t| t.id == *transaction_id)
                    .map(|t| t.user_category.clone());
                let conn = Connection::open(&self.db_path)?;
                let cat = old_category.as_deref().unwrap_or("");
                update_user_category(&conn, transaction_id, cat)?;
                if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *transaction_id) {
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
            UndoAction::SetCleared { transaction_id, old_cleared } => {
                let current = self.all_transactions.iter()
                    .find(|t| t.id == *transaction_id)
                    .map(|t| t.cleared)
                    .unwrap_or(false);
                let conn = Connection::open(&self.db_path)?;
                set_transaction_cleared(&conn, transaction_id, *old_cleared)?;
                if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *transaction_id) {
                    tx.cleared = *old_cleared;
                }
                Ok(UndoAction::SetCleared {
                    transaction_id: transaction_id.clone(),
                    old_cleared: current,
                })
            }
            UndoAction::SetNextMonth { transaction_id, old_next_month } => {
                let current = self.all_transactions.iter()
                    .find(|t| t.id == *transaction_id)
                    .map(|t| t.next_month)
                    .unwrap_or(false);
                let conn = Connection::open(&self.db_path)?;
                set_transaction_next_month(&conn, transaction_id, *old_next_month)?;
                if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *transaction_id) {
                    tx.next_month = *old_next_month;
                }
                Ok(UndoAction::SetNextMonth {
                    transaction_id: transaction_id.clone(),
                    old_next_month: current,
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

    fn push_undo(&mut self, action: UndoAction) {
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

    pub(crate) fn handle_navigation_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::TogglePanel => self.toggle_panel(),
            Action::ClosePanel => {
                if self.focus == Focus::CategoryPanel {
                    self.focus = Focus::Main;
                } else if self.category_panel_open {
                    self.category_panel_open = false;
                } else if self.panel_open {
                    self.panel_open = false;
                    self.focus = Focus::Main;
                }
            }
            Action::SwitchFocus => {
                self.focus = match self.focus {
                    Focus::Accounts => Focus::Main,
                    Focus::Main => Focus::Accounts,
                    Focus::CategoryPanel => Focus::Main,
                };
            }
            Action::SelectItem => {
                self.focus = Focus::Main;
            }
            Action::NavigateLeft => {
                if let ViewMode::Budget = self.view_mode {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.previous_month(&self.all_transactions, &self.archived_account_names);
                        budget.ensure_selected_visible(DEFAULT_VISIBLE_MONTHS);
                        self.reload_budgets();
                        self.reset_category_panel();
                    }
                }
            }
            Action::NavigateRight => {
                if let ViewMode::Budget = self.view_mode {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.next_month(&self.all_transactions, &self.archived_account_names);
                        budget.ensure_selected_visible(DEFAULT_VISIBLE_MONTHS);
                        self.reload_budgets();
                        self.reset_category_panel();
                    }
                }
            }
            Action::FocusLeft => {
                if self.focus == Focus::CategoryPanel {
                    self.focus = Focus::Main;
                } else if self.focus == Focus::Main {
                    if !self.panel_open {
                        self.panel_open = true;
                    }
                    self.focus = Focus::Accounts;
                }
            }
            Action::FocusRight => {
                if self.focus == Focus::Accounts {
                    self.focus = Focus::Main;
                } else if self.focus == Focus::Main
                    && self.view_mode == ViewMode::Budget
                    && self.category_panel_open
                {
                    self.focus = Focus::CategoryPanel;
                    self.reset_category_panel();
                }
            }
            Action::MoveDown => {
                if matches!(self.view_mode, ViewMode::Budget) {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.move_down(&self.all_transactions, &self.archived_account_names);
                        self.category_order = budget.category_order.clone();
                        self.save_category_order()?;
                    }
                } else if self.focus == Focus::Accounts {
                    if self.account_panel.move_down() {
                        self.with_db(|conn| save_account_order(conn, &self.account_panel.get_order()))?;
                    }
                    self.update_filter();
                }
            }
            Action::MoveUp => {
                if matches!(self.view_mode, ViewMode::Budget) {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.move_up(&self.all_transactions, &self.archived_account_names);
                        self.category_order = budget.category_order.clone();
                        self.save_category_order()?;
                    }
                } else if self.focus == Focus::Accounts {
                    if self.account_panel.move_up() {
                        self.with_db(|conn| save_account_order(conn, &self.account_panel.get_order()))?;
                    }
                    self.update_filter();
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_archive_action(&mut self) -> Result<()> {
        if self.focus != Focus::Accounts {
            return Ok(());
        }
        let Some(account_name) = self.account_panel.selected_account().map(|s| s.to_string()) else {
            return Ok(());
        };
        let conn = Connection::open(&self.db_path)?;
        if self.archived_account_names.contains(&account_name) {
            unarchive_account(&conn, &account_name)?;
            self.archived_account_names.retain(|n| n != &account_name);
            self.account_panel.unarchive_selected();
        } else {
            archive_account(&conn, &account_name)?;
            self.archived_account_names.push(account_name);
            self.account_panel.archive_selected();
        }
        Ok(())
    }

    fn handle_category_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::OpenCategoryPicker => self.open_category_picker(None)?,
            Action::OpenCategoryPickerForTransaction(idx) => self.open_category_picker(Some(idx))?,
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
                let any_uncleared = selected_indices
                    .iter()
                    .any(|&idx| !self.all_transactions[idx].cleared && !self.all_transactions[idx].reconciled);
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
        let undo_data = self.all_transactions.get(idx)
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
        let undo_data = self.category_panel_selected_transaction()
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
        let undo_data = self.selected_transaction()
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
        let undo_data = self.selected_transaction()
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
        let undo_data = self.category_panel_selected_transaction()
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
        let undo_data = self.all_transactions.get(idx)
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
        let undo_data = self.selected_transaction()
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
        let undo_data = self.category_panel_selected_transaction()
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
        let undo_data = self.all_transactions.get(idx)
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

    fn sync_similar_transactions_modal(&mut self, idx: usize) {
        if let ActiveModal::SimilarTransactions(ref mut modal) = self.active_modal {
            if let Some(t) = self.all_transactions.get(idx).cloned() {
                modal.update_transaction(idx, t);
            }
        }
    }

    fn handle_reconciliation_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::OpenReconciliation => {
                let accounts: Vec<String> = self.account_panel.active_accounts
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

    fn handle_budget_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::OpenHeaderEditor => {
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(TextEditorKind::Header));
            }
            Action::OpenCategoryEditor => {
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(TextEditorKind::Category));
            }
            Action::ConfirmDeleteHeader => {
                if let Some(ref budget) = self.budget_view {
                    if let Some(header) = budget.selected_header() {
                        self.active_modal = ActiveModal::Confirm(ConfirmModal::new(
                            "Delete Header".into(),
                            format!("Delete header \"{}\"?", header),
                            Action::DeleteHeader,
                        ));
                    }
                }
            }
            Action::DeleteHeader => {
                if let Some(ref mut budget) = self.budget_view {
                    if let Some(deleted_header) = budget.delete_header(&self.all_transactions, &self.archived_account_names) {
                        self.category_order = budget.category_order.clone();
                        self.save_category_order()?;
                        self.save_folded_header(&deleted_header, false)?;
                    }
                }
            }
            Action::ConfirmDeleteCategory => {
                if let Some(ref budget) = self.budget_view {
                    if let Some(category) = budget.selected_category() {
                        self.active_modal = ActiveModal::CategoryDeletePicker(
                            CategoryDeletePickerModal::new(category.to_string())
                        );
                    }
                }
            }
            Action::OpenCategoryPickerForReassign(old_category) => {
                let categories = self.load_categories_or_empty();
                let categories_filtered: Vec<String> = categories.into_iter()
                    .filter(|c| c != &old_category)
                    .collect();
                self.active_modal = ActiveModal::CategoryPicker(
                    CategoryPickerModal::new_for_reassign(categories_filtered, old_category)
                );
            }
            Action::DeleteCategoryReassign(old_category, new_category) => {
                let affected_ids = self.with_db(|conn| reassign_category(conn, &old_category, &new_category))?;
                for id in &affected_ids {
                    if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *id) {
                        tx.user_category = Some(new_category.clone());
                    }
                }
                self.finalize_category_deletion(&old_category)?;
            }
            Action::DeleteCategoryUnassign(category) => {
                let affected_ids = self.with_db(|conn| unassign_category(conn, &category))?;
                for id in &affected_ids {
                    if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *id) {
                        tx.user_category = None;
                    }
                }
                self.finalize_category_deletion(&category)?;
            }
            Action::OpenBudgetEditor => {
                if let Some(ref budget) = self.budget_view {
                    if let Some(cs) = budget.selected_category_sum() {
                        let category = cs.category.clone();
                        let stats = calculate_category_stats(
                            &self.all_transactions,
                            &category,
                            &self.archived_account_names,
                            self.budget_start_date.as_deref(),
                        );
                        let selected_month = budget.selected_month().to_string();
                        let last_month_budget = budget.all_budgets
                            .get(&selected_month)
                            .and_then(|m| m.get(&category))
                            .copied();
                        let needed = cs.needed();
                        let needed_opt = if needed > rust_decimal::Decimal::ZERO { Some(needed) } else { None };
                        let net = cs.net();
                        self.active_modal = ActiveModal::BudgetEditor(BudgetEditorModal::new(
                            category,
                            needed_opt,
                            net,
                            last_month_budget,
                            stats.avg_3_months,
                            stats.avg_6_months,
                            stats.avg_12_months,
                        ));
                    }
                }
            }
            Action::SetBudget(category, amount) => {
                if let Some(ref mut budget) = self.budget_view {
                    let month = budget.selected_month().to_string();
                    budget.set_budget(&category, amount);
                    self.with_db(|conn| save_budget(conn, &category, &month, amount))?;
                }
            }
            Action::ClearBudget(category) => {
                if let Some(ref mut budget) = self.budget_view {
                    let month = budget.selected_month().to_string();
                    budget.clear_budget(&category);
                    self.with_db(|conn| delete_budget(conn, &category, &month))?;
                }
            }
            Action::OpenBulkBudgetPicker => {
                self.active_modal = ActiveModal::BulkBudgetPicker(BulkBudgetPickerModal::new());
            }
            Action::ApplyBulkBudget(option) => {
                let assignments_and_month = if let Some(ref budget) = self.budget_view {
                    let month = budget.selected_month().to_string();
                    let assignments = budget.get_bulk_budget_assignments(option);
                    Some((assignments, month))
                } else {
                    None
                };
                if let Some((assignments, month)) = assignments_and_month {
                    for (category, amount) in &assignments {
                        if let Some(ref mut budget) = self.budget_view {
                            budget.set_budget(category, *amount);
                        }
                        self.with_db(|conn| save_budget(conn, category, &month, *amount))?;
                    }
                }
            }
            Action::OpenTargetEditor => {
                if let Some(ref budget) = self.budget_view {
                    if let Some(category) = budget.selected_category() {
                        let existing = budget.targets.iter().find(|t| t.category_name == category);
                        self.active_modal = ActiveModal::TargetEditor(TargetEditorModal::new(
                            category.to_string(),
                            existing.map(|t| t.target_amount),
                            existing.map(|t| t.target_date.as_str()),
                        ));
                    }
                }
            }
            Action::SetTarget(category, amount, date) => {
                let target = crate::models::CategoryTarget {
                    id: format!("target-{}", category),
                    category_name: category,
                    target_amount: amount,
                    target_date: date,
                    saved_amount: rust_decimal::Decimal::ZERO,
                    created_at: chrono::Local::now().format("%Y-%m-%d").to_string(),
                };
                self.with_db(|conn| save_category_target(conn, &target))?;
                self.reload_targets();
            }
            Action::DeleteTarget(category) => {
                let id = format!("target-{}", category);
                self.with_db(|conn| delete_category_target(conn, &id))?;
                self.reload_targets();
            }
            Action::ToggleHidden => {
                if let Some(ref mut budget) = self.budget_view {
                    if let Some(category) = budget.selected_category().map(|s| s.to_string()) {
                        let is_now_hidden = budget.toggle_hidden(&category, &self.all_transactions, &self.archived_account_names);
                        self.hidden_categories = budget.hidden_categories.clone();
                        self.save_hidden_category(&category, is_now_hidden)?;
                    }
                }
            }
            Action::ToggleIgnored => {
                if let Some(ref mut budget) = self.budget_view {
                    if let Some(category) = budget.selected_category().map(|s| s.to_string()) {
                        let was_hidden = self.hidden_categories.contains(&category);
                        let is_now_ignored = budget.toggle_ignored(&category, &self.all_transactions, &self.archived_account_names);
                        self.ignored_categories = budget.ignored_categories.clone();
                        self.hidden_categories = budget.hidden_categories.clone();
                        self.save_ignored_category(&category, is_now_ignored)?;
                        if was_hidden && is_now_ignored {
                            self.save_hidden_category(&category, false)?;
                        }
                    }
                }
            }
            Action::ToggleRollover => {
                if let Some(ref mut budget) = self.budget_view {
                    if let Some(category) = budget.selected_category().map(|s| s.to_string()) {
                        let is_now_disabled = budget.toggle_rollover(&category, &self.all_transactions, &self.archived_account_names);
                        self.rollover_disabled_categories = budget.rollover_disabled_categories.clone();
                        self.save_rollover_disabled(&category, is_now_disabled)?;
                    }
                }
            }
            Action::ToggleCategoryPanel => {
                if self.budget_view.as_ref().and_then(|b| b.selected_category()).is_some() {
                    self.category_panel_open = !self.category_panel_open;
                    self.reset_category_panel();
                }
            }
            Action::GoToCurrentMonth => {
                if let ViewMode::Budget = self.view_mode {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.go_to_current_month(&self.all_transactions, &self.archived_account_names);
                        budget.ensure_selected_visible(DEFAULT_VISIBLE_MONTHS);
                        self.reload_budgets();
                        self.reset_category_panel();
                    }
                }
            }
            Action::ToggleFold => {
                if let Some(ref mut budget) = self.budget_view {
                    if let Some(header) = budget.selected_header().map(|s| s.to_string()) {
                        let is_now_folded = budget.toggle_fold(&header, &self.all_transactions, &self.archived_account_names);
                        self.save_folded_header(&header, is_now_folded)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn finalize_category_deletion(&mut self, category: &str) -> Result<()> {
        if let Some(ref mut budget) = self.budget_view {
            budget.delete_category(category, &self.all_transactions, &self.archived_account_names);
            self.category_order = budget.category_order.clone();
            self.hidden_categories = budget.hidden_categories.clone();
            self.ignored_categories = budget.ignored_categories.clone();
        }
        self.save_category_order()
    }

    fn handle_schedule_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::OpenScheduleEditor => {
                let categories = self.load_categories_or_empty();
                self.active_modal = ActiveModal::ScheduleEditor(ScheduleEditorModal::new(categories));
            }
            Action::EditSchedule => {
                if let Some(ref schedule_view) = self.schedule_view {
                    if let Some(schedule) = schedule_view.selected() {
                        let categories = self.load_categories_or_empty();
                        self.active_modal = ActiveModal::ScheduleEditor(
                            ScheduleEditorModal::from_schedule(schedule, categories),
                        );
                    }
                }
            }
            Action::SaveSchedule => {
                self.save_schedule()?;
            }
            Action::ConfirmDeleteSchedule => {
                if let Some(ref schedule_view) = self.schedule_view {
                    if let Some(schedule) = schedule_view.selected() {
                        self.active_modal = ActiveModal::Confirm(ConfirmModal::new(
                            "Delete Schedule".into(),
                            format!("Delete \"{}\"?", schedule.description),
                            Action::DeleteSchedule,
                        ));
                    }
                }
            }
            Action::DeleteSchedule => {
                if let Some(ref mut schedule_view) = self.schedule_view {
                    if let Some(id) = schedule_view.delete_selected() {
                        self.with_db(|conn| delete_scheduled_transaction(conn, &id))?;
                    }
                }
            }
            Action::OpenTransactionMatcher => {
                if let Some(ref schedule_view) = self.schedule_view {
                    if let Some(schedule) = schedule_view.selected() {
                        let conn = Connection::open(&self.db_path)?;
                        let candidates = get_candidate_transactions(&conn, schedule)?;
                        self.active_modal = ActiveModal::TransactionMatcher(
                            TransactionMatcherModal::new(schedule.id.clone(), candidates),
                        );
                    }
                }
            }
            Action::MatchTransaction(schedule_id, transaction_id) => {
                self.match_transaction(&schedule_id, &transaction_id)?;
            }
            Action::OpenScheduleEditorFromSuggestion => {
                if let Some(ref schedule_view) = self.schedule_view {
                    if let Some(suggestion) = schedule_view.selected_suggestion() {
                        let categories = self.load_categories_or_empty();
                        self.active_modal = ActiveModal::ScheduleEditor(
                            ScheduleEditorModal::from_suggestion(suggestion, categories),
                        );
                    }
                }
            }
            Action::IgnoreRecurringSuggestion(suggestion_id) => {
                self.with_db(|conn| ignore_recurring_suggestion(conn, &suggestion_id))?;
                if let Some(ref mut schedule_view) = self.schedule_view {
                    schedule_view.ignore_selected_suggestion();
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn load_categories_or_empty(&self) -> Vec<String> {
        Connection::open(&self.db_path)
            .ok()
            .and_then(|conn| load_categories(&conn).ok())
            .unwrap_or_default()
    }

    fn save_schedule(&mut self) -> Result<()> {
        let ActiveModal::ScheduleEditor(ref editor) = self.active_modal else {
            return Ok(());
        };
        let Some(schedule) = editor.to_scheduled_transaction() else {
            return Ok(());
        };
        let conn = Connection::open(&self.db_path)?;
        save_scheduled_transaction(&conn, &schedule)?;
        if let Some(ref mut schedule_view) = self.schedule_view {
            if editor.id.is_some() {
                let schedules = load_scheduled_transactions(&conn)?;
                schedule_view.refresh(schedules);
            } else {
                schedule_view.add(schedule);
            }
        }
        self.detect_recurring_suggestions();
        Ok(())
    }

    fn match_transaction(&mut self, schedule_id: &str, transaction_id: &str) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        save_schedule_match(&conn, schedule_id, transaction_id)?;

        if let Some(ref schedule_view) = self.schedule_view {
            if let Some(schedule) = schedule_view.schedules.iter().find(|s| s.id == schedule_id) {
                if let Some(next_date) = schedule.recurrence.calculate_next_date(&schedule.next_date) {
                    update_schedule_next_date(&conn, schedule_id, &next_date)?;
                } else {
                    delete_scheduled_transaction(&conn, schedule_id)?;
                }
            }
        }

        if let Some(ref mut schedule_view) = self.schedule_view {
            let schedules = load_scheduled_transactions(&conn)?;
            schedule_view.refresh(schedules);
        }
        Ok(())
    }

    fn handle_search_action(&mut self, action: Action) -> Result<()> {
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

    fn handle_save_budget_start_date(&mut self, date: Option<String>) -> Result<()> {
        self.with_db(|conn| {
            save_budget_start_date(conn, date.as_deref())
        })?;
        self.budget_start_date = date.clone();
        if let Some(ref mut settings) = self.settings_view {
            settings.budget_start_date = date;
        }
        Ok(())
    }

    fn handle_rename_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::OpenRenameHeader(old_name) => {
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(
                    TextEditorKind::RenameHeader(old_name),
                ));
            }
            Action::RenameHeader(old_name, new_name) => {
                let was_folded = self.budget_view.as_ref()
                    .map(|b| b.folded_headers.contains(&old_name))
                    .unwrap_or(false);
                if let Some(ref mut budget) = self.budget_view {
                    budget.rename_header(&old_name, &new_name);
                    self.category_order = budget.category_order.clone();
                }
                self.save_category_order()?;
                if was_folded {
                    self.save_folded_header(&old_name, false)?;
                    self.save_folded_header(&new_name, true)?;
                }
            }
            Action::OpenRenameCategory(old_name) => {
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(
                    TextEditorKind::RenameCategory(old_name),
                ));
            }
            Action::RenameCategory(old_name, new_name) => {
                let affected_ids = self.with_db(|conn| rename_category(conn, &old_name, &new_name))?;
                for id in &affected_ids {
                    if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *id) {
                        tx.user_category = Some(new_name.clone());
                    }
                }
                if let Some(ref mut budget) = self.budget_view {
                    budget.rename_category(&old_name, &new_name);
                    budget.refresh(&self.all_transactions, &self.archived_account_names);
                    self.category_order = budget.category_order.clone();
                }
                if let Some(ref mut schedule_view) = self.schedule_view {
                    for schedule in &mut schedule_view.schedules {
                        if schedule.category == old_name {
                            schedule.category = new_name.clone();
                        }
                    }
                }
            }
            Action::OpenRenamePayee(old_payee) => {
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(
                    TextEditorKind::RenamePayee(old_payee),
                ));
            }
            Action::RenamePayee(old_payee, new_payee) => {
                let affected_ids = self.with_db(|conn| rename_payee(conn, &old_payee, &new_payee))?;
                for id in &affected_ids {
                    if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *id) {
                        tx.description = new_payee.clone();
                    }
                }
            }
            Action::OpenRenameSchedulePayee(old_payee) => {
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(
                    TextEditorKind::RenameSchedulePayee(old_payee),
                ));
            }
            Action::RenameSchedulePayee(old_payee, new_payee) => {
                self.with_db(|conn| rename_schedule_payee(conn, &old_payee, &new_payee))?;
                if let Some(ref mut schedule_view) = self.schedule_view {
                    for schedule in &mut schedule_view.schedules {
                        if schedule.description == old_payee {
                            schedule.description = new_payee.clone();
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
