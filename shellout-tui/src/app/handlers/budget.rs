use crate::action::{Action, UndoAction};
use crate::components::budget::DEFAULT_VISIBLE_MONTHS;
use crate::modals::{
    BudgetEditorModal, CategoryPickerModal, ConfirmModal, TargetEditorModal, TextEditorKind,
    TextEditorModal, bulk_budget_picker, category_delete_picker,
};
use crate::status::StatusMessage;
use crate::utils::calculate_category_stats;
use crate::write_queue::WriteOp;

use super::super::{ActiveModal, App, ViewMode};

impl App {
    pub(crate) fn handle_budget_action(&mut self, action: Action) {
        match action {
            Action::OpenHeaderEditor => {
                self.active_modal =
                    ActiveModal::TextEditor(TextEditorModal::new(TextEditorKind::Header));
            }
            Action::OpenCategoryEditor => {
                self.active_modal =
                    ActiveModal::TextEditor(TextEditorModal::new(TextEditorKind::Category));
            }
            Action::ConfirmDeleteHeader => {
                if let Some(ref budget) = self.budget_view
                    && let Some(header) = budget.selected_header()
                {
                    self.active_modal = ActiveModal::Confirm(ConfirmModal::new(
                        "Delete Header".into(),
                        format!("Delete header \"{}\"?", header),
                        Action::DeleteHeader,
                    ));
                }
            }
            Action::DeleteHeader => {
                if let Some(ref mut budget) = self.budget_view
                    && let Some(deleted_header) =
                        budget.delete_header(&self.all_transactions, &self.archived_account_names)
                {
                    self.category_order = budget.category_order.clone();
                    self.save_category_order();
                    self.save_folded_header(&deleted_header, false);
                    self.set_status(StatusMessage::success("Header deleted"));
                }
            }
            Action::ConfirmDeleteCategory => {
                if let Some(ref budget) = self.budget_view
                    && let Some(category) = budget.selected_category()
                {
                    self.active_modal = ActiveModal::CategoryDeletePicker(
                        category_delete_picker::new(category.to_string()),
                    );
                }
            }
            Action::OpenCategoryPickerForReassign(old_category) => {
                let categories = self.load_categories_or_empty();
                let categories_filtered: Vec<String> = categories
                    .into_iter()
                    .filter(|c| c != &old_category)
                    .collect();
                self.active_modal = ActiveModal::CategoryPicker(
                    CategoryPickerModal::new_for_reassign(categories_filtered, old_category),
                );
            }
            Action::DeleteCategoryReassign(old_category, new_category) => {
                // Compute affected IDs locally
                let affected_ids: Vec<String> = self
                    .all_transactions
                    .iter()
                    .filter(|t| t.display_category() == old_category)
                    .map(|t| t.id.clone())
                    .collect();
                for id in &affected_ids {
                    if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *id) {
                        tx.user_category = Some(new_category.clone());
                    }
                }
                self.enqueue_write(WriteOp::ReassignCategory {
                    old_category: old_category.clone(),
                    new_category,
                });
                self.finalize_category_deletion(&old_category);
                self.set_status(StatusMessage::success("Category deleted"));
            }
            Action::DeleteCategoryUnassign(category) => {
                // Compute affected IDs locally
                let affected_ids: Vec<String> = self
                    .all_transactions
                    .iter()
                    .filter(|t| t.display_category() == category)
                    .map(|t| t.id.clone())
                    .collect();
                for id in &affected_ids {
                    if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *id) {
                        tx.user_category = None;
                    }
                }
                self.enqueue_write(WriteOp::UnassignCategory {
                    category: category.clone(),
                });
                self.finalize_category_deletion(&category);
                self.set_status(StatusMessage::success("Category deleted"));
            }
            Action::OpenBudgetEditor => {
                if let Some(ref budget) = self.budget_view
                    && let Some(cs) = budget.selected_category_sum()
                {
                    let category = cs.category.clone();
                    let stats = calculate_category_stats(
                        &self.all_transactions,
                        &category,
                        &self.archived_account_names,
                        self.budget_start_date.as_deref(),
                    );
                    let selected_month = budget.selected_month().to_string();
                    let last_month_budget =
                        crate::components::budget::previous_month(&selected_month)
                            .and_then(|prev| budget.all_budgets.get(&prev))
                            .and_then(|m| m.get(&category))
                            .copied();
                    let current_budget = budget
                        .all_budgets
                        .get(&selected_month)
                        .and_then(|m| m.get(&category))
                        .copied();
                    let needed = cs.needed();
                    self.active_modal = ActiveModal::BudgetEditor(BudgetEditorModal::new(
                        category,
                        Some(needed),
                        last_month_budget,
                        stats.avg_12_months,
                        current_budget,
                    ));
                }
            }
            Action::SetBudget(category, amount) => {
                if let Some(ref mut budget) = self.budget_view {
                    let month = budget.selected_month().to_string();
                    let old_amount = budget
                        .all_budgets
                        .get(&month)
                        .and_then(|m| m.get(&category))
                        .copied();
                    budget.set_budget(
                        &category,
                        amount,
                        &self.all_transactions,
                        &self.archived_account_names,
                    );
                    self.enqueue_write(WriteOp::SaveBudget {
                        category: category.clone(),
                        month: month.clone(),
                        amount,
                    });
                    self.push_undo(UndoAction::SetBudget {
                        category,
                        month,
                        old_amount,
                    });
                    self.set_status(StatusMessage::success("Budget saved"));
                }
            }
            Action::ClearBudget(category) => {
                if let Some(ref mut budget) = self.budget_view {
                    let month = budget.selected_month().to_string();
                    let old_amount = budget
                        .all_budgets
                        .get(&month)
                        .and_then(|m| m.get(&category))
                        .copied();
                    budget.clear_budget(
                        &category,
                        &self.all_transactions,
                        &self.archived_account_names,
                    );
                    self.enqueue_write(WriteOp::DeleteBudget {
                        category: category.clone(),
                        month: month.clone(),
                    });
                    if old_amount.is_some() {
                        self.push_undo(UndoAction::SetBudget {
                            category,
                            month,
                            old_amount,
                        });
                        self.set_status(StatusMessage::success("Budget cleared"));
                    }
                }
            }
            Action::OpenBulkBudgetPicker => {
                self.active_modal = ActiveModal::BulkBudgetPicker(bulk_budget_picker::new());
            }
            Action::ApplyBulkBudget(option) => {
                let assignments_and_month = if let Some(ref budget) = self.budget_view {
                    let month = budget.selected_month().to_string();
                    let assignments = budget.get_bulk_budget_assignments(option);
                    let old_values: Vec<_> = assignments
                        .iter()
                        .map(|(cat, _)| {
                            let old = budget
                                .all_budgets
                                .get(&month)
                                .and_then(|m| m.get(cat))
                                .copied();
                            (cat.clone(), old)
                        })
                        .collect();
                    Some((assignments, month, old_values))
                } else {
                    None
                };
                if let Some((assignments, month, old_values)) = assignments_and_month {
                    let count = assignments.len();
                    if let Some(ref mut budget) = self.budget_view {
                        budget.set_budgets_bulk(
                            &assignments,
                            &self.all_transactions,
                            &self.archived_account_names,
                        );
                    }
                    for (category, amount) in &assignments {
                        self.enqueue_write(WriteOp::SaveBudget {
                            category: category.clone(),
                            month: month.clone(),
                            amount: *amount,
                        });
                    }
                    let undo_actions: Vec<_> = old_values
                        .into_iter()
                        .map(|(category, old_amount)| UndoAction::SetBudget {
                            category,
                            month: month.clone(),
                            old_amount,
                        })
                        .collect();
                    if !undo_actions.is_empty() {
                        self.push_undo(UndoAction::Batch(undo_actions));
                    }
                    if count > 0 {
                        self.set_status(StatusMessage::success(format!(
                            "{} budgets updated",
                            count
                        )));
                    }
                }
            }
            Action::OpenTargetEditor => {
                if let Some(ref budget) = self.budget_view
                    && let Some(category) = budget.selected_category()
                {
                    let existing = budget.targets.iter().find(|t| t.category_name == category);
                    self.active_modal = ActiveModal::TargetEditor(TargetEditorModal::new(
                        category.to_string(),
                        existing.map(|t| t.target_amount),
                        existing.map(|t| t.target_date.as_str()),
                        existing.and_then(|t| t.recurrence),
                    ));
                }
            }
            Action::SetTarget(category, amount, date, recurrence) => {
                let target = crate::models::CategoryTarget {
                    id: format!("target-{}", category),
                    category_name: category,
                    target_amount: amount,
                    target_date: date,
                    saved_amount: rust_decimal::Decimal::ZERO,
                    created_at: chrono::Local::now().format("%Y-%m-%d").to_string(),
                    recurrence,
                };
                self.enqueue_write(WriteOp::SaveTarget {
                    target: target.clone(),
                });
                // Update targets locally
                if let Some(ref mut budget) = self.budget_view {
                    budget.targets.retain(|t| t.id != target.id);
                    budget.targets.push(target);
                    budget.refresh(&self.all_transactions, &self.archived_account_names);
                }
                let msg = if recurrence.is_some() {
                    "Recurring target saved"
                } else {
                    "Target saved"
                };
                self.set_status(StatusMessage::success(msg));
            }
            Action::DeleteTarget(category) => {
                let id = format!("target-{}", category);
                self.enqueue_write(WriteOp::DeleteTarget { id: id.clone() });
                // Update targets locally
                if let Some(ref mut budget) = self.budget_view {
                    budget.targets.retain(|t| t.id != id);
                    budget.refresh(&self.all_transactions, &self.archived_account_names);
                }
                self.set_status(StatusMessage::success("Target deleted"));
            }
            Action::ToggleHidden => {
                if let Some(ref mut budget) = self.budget_view
                    && let Some(category) = budget.selected_category().map(|s| s.to_string())
                {
                    let is_now_hidden = budget.toggle_hidden(
                        &category,
                        &self.all_transactions,
                        &self.archived_account_names,
                    );
                    self.hidden_categories = budget.hidden_categories.clone();
                    self.save_hidden_category(&category, is_now_hidden);
                }
            }
            Action::ToggleIgnored => {
                if let Some(ref mut budget) = self.budget_view
                    && let Some(category) = budget.selected_category().map(|s| s.to_string())
                {
                    let was_hidden = self.hidden_categories.contains(&category);
                    let is_now_ignored = budget.toggle_ignored(
                        &category,
                        &self.all_transactions,
                        &self.archived_account_names,
                    );
                    self.ignored_categories = budget.ignored_categories.clone();
                    self.hidden_categories = budget.hidden_categories.clone();
                    self.save_ignored_category(&category, is_now_ignored);
                    if was_hidden && is_now_ignored {
                        self.save_hidden_category(&category, false);
                    }
                }
            }
            Action::ToggleInflowCategory => {
                if let Some(ref mut budget) = self.budget_view
                    && let Some(category) = budget.selected_category().map(|s| s.to_string())
                {
                    let is_now_inflow = budget.toggle_inflow_category(
                        &category,
                        &self.all_transactions,
                        &self.archived_account_names,
                    );
                    self.inflow_categories = budget.inflow_categories.clone();
                    self.save_inflow_category(&category, is_now_inflow);
                }
            }
            Action::ToggleCategoryPanel => {
                if self
                    .budget_view
                    .as_ref()
                    .and_then(|b| b.selected_category())
                    .is_some()
                {
                    self.category_panel_open = !self.category_panel_open;
                    self.reset_category_panel();
                }
            }
            Action::GoToCurrentMonth => {
                if let ViewMode::Budget = self.view_mode
                    && let Some(ref mut budget) = self.budget_view
                {
                    budget
                        .go_to_current_month(&self.all_transactions, &self.archived_account_names);
                    budget.ensure_selected_visible(DEFAULT_VISIBLE_MONTHS);
                    self.reload_budgets();
                    self.reset_category_panel();
                }
            }
            Action::ToggleFold => {
                if let Some(ref mut budget) = self.budget_view
                    && let Some(header) = budget.selected_header().map(|s| s.to_string())
                {
                    let is_now_folded = budget.toggle_fold(
                        &header,
                        &self.all_transactions,
                        &self.archived_account_names,
                    );
                    self.save_folded_header(&header, is_now_folded);
                }
            }
            Action::ApproveCategoryTransactions => {
                let indices = self.category_panel_transaction_indices();

                if indices.is_empty() {
                    return;
                }

                let any_uncleared = indices
                    .iter()
                    .any(|&idx| !self.all_transactions[idx].cleared);
                let new_cleared = any_uncleared;

                let undo_actions: Vec<UndoAction> = indices
                    .iter()
                    .filter(|&&idx| self.all_transactions[idx].cleared != new_cleared)
                    .map(|&idx| UndoAction::SetCleared {
                        transaction_id: self.all_transactions[idx].id.clone(),
                        old_cleared: self.all_transactions[idx].cleared,
                    })
                    .collect();
                if !undo_actions.is_empty() {
                    self.push_undo(UndoAction::Batch(undo_actions));
                }

                let ids: Vec<String> = indices
                    .iter()
                    .filter(|&&idx| self.all_transactions[idx].cleared != new_cleared)
                    .map(|&idx| self.all_transactions[idx].id.clone())
                    .collect();

                if !ids.is_empty() {
                    self.enqueue_write(WriteOp::SetClearedBulk {
                        ids: ids.clone(),
                        cleared: new_cleared,
                    });
                    for &idx in &indices {
                        self.all_transactions[idx].cleared = new_cleared;
                    }
                    let msg = if new_cleared {
                        format!("{} approved", ids.len())
                    } else {
                        format!("{} unapproved", ids.len())
                    };
                    self.set_status(StatusMessage::success(msg));
                }

                if let Some(ref mut budget) = self.budget_view {
                    budget.refresh(&self.all_transactions, &self.archived_account_names);
                }
                self.reset_category_panel();
            }
            _ => {}
        }
    }

    fn finalize_category_deletion(&mut self, category: &str) {
        if let Some(ref mut budget) = self.budget_view {
            budget.delete_category(
                category,
                &self.all_transactions,
                &self.archived_account_names,
            );
            self.category_order = budget.category_order.clone();
            self.hidden_categories = budget.hidden_categories.clone();
            self.ignored_categories = budget.ignored_categories.clone();
        }
        self.save_category_order();
    }
}
