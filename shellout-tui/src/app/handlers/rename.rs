use crate::action::{Action, UndoAction};
use crate::modals::{TextEditorKind, TextEditorModal};
use crate::status::StatusMessage;
use crate::write_queue::WriteOp;

use super::super::{ActiveModal, App};

impl App {
    pub(crate) fn handle_rename_action(&mut self, action: Action) {
        match action {
            Action::OpenEditNote(id) => {
                let current_notes = self
                    .all_transactions
                    .iter()
                    .find(|t| t.id == id)
                    .and_then(|t| t.notes.clone())
                    .unwrap_or_default();
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(
                    TextEditorKind::EditNote(id, current_notes),
                ));
            }
            Action::SetNote(id, notes) => {
                let old_notes = self
                    .all_transactions
                    .iter()
                    .find(|t| t.id == id)
                    .and_then(|t| t.notes.clone());
                self.push_undo(UndoAction::SetNote {
                    transaction_id: id.clone(),
                    old_notes,
                });
                if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == id) {
                    tx.notes = notes.clone();
                }
                self.enqueue_write(WriteOp::SetNote {
                    id,
                    notes: notes.clone(),
                });
                if notes.is_some() {
                    self.set_status(StatusMessage::success("Note saved".to_string()));
                } else {
                    self.set_status(StatusMessage::success("Note cleared".to_string()));
                }
            }
            Action::OpenRenameHeader(old_name) => {
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(
                    TextEditorKind::RenameHeader(old_name),
                ));
            }
            Action::RenameHeader(old_name, new_name) => {
                let was_folded = self
                    .budget_view
                    .as_ref()
                    .map(|b| b.folded_headers.contains(&old_name))
                    .unwrap_or(false);
                if let Some(ref mut budget) = self.budget_view {
                    budget.rename_header(&old_name, &new_name);
                    self.category_order = budget.category_order.clone();
                }
                self.save_category_order();
                if was_folded {
                    self.save_folded_header(&old_name, false);
                    self.save_folded_header(&new_name, true);
                }
                self.set_status(StatusMessage::success(format!("Renamed to {}", new_name)));
            }
            Action::OpenRenameCategory(old_name) => {
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(
                    TextEditorKind::RenameCategory(old_name),
                ));
            }
            Action::RenameCategory(old_name, new_name) => {
                // Compute affected IDs locally
                let affected_ids: Vec<String> = self
                    .all_transactions
                    .iter()
                    .filter(|t| t.display_category() == old_name)
                    .map(|t| t.id.clone())
                    .collect();
                for id in &affected_ids {
                    if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *id) {
                        tx.user_category = Some(new_name.clone());
                    }
                }
                self.enqueue_write(WriteOp::RenameCategory {
                    old_name: old_name.clone(),
                    new_name: new_name.clone(),
                });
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
                self.set_status(StatusMessage::success(format!("Renamed to {}", new_name)));
            }
            Action::OpenRenamePayee(old_payee) => {
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(
                    TextEditorKind::RenamePayee(old_payee),
                ));
            }
            Action::RenamePayee(old_payee, new_payee) => {
                // Compute affected IDs locally
                let affected_ids: Vec<String> = self
                    .all_transactions
                    .iter()
                    .filter(|t| t.description == old_payee)
                    .map(|t| t.id.clone())
                    .collect();
                for id in &affected_ids {
                    if let Some(tx) = self.all_transactions.iter_mut().find(|t| t.id == *id) {
                        tx.description = new_payee.clone();
                    }
                }
                self.enqueue_write(WriteOp::RenamePayee {
                    old_payee,
                    new_payee: new_payee.clone(),
                });
                self.set_status(StatusMessage::success(format!("Renamed to {}", new_payee)));
            }
            Action::OpenRenameSchedulePayee(old_payee) => {
                self.active_modal = ActiveModal::TextEditor(TextEditorModal::new(
                    TextEditorKind::RenameSchedulePayee(old_payee),
                ));
            }
            Action::RenameSchedulePayee(old_payee, new_payee) => {
                self.enqueue_write(WriteOp::RenameSchedulePayee {
                    old_payee: old_payee.clone(),
                    new_payee: new_payee.clone(),
                });
                if let Some(ref mut schedule_view) = self.schedule_view {
                    for schedule in &mut schedule_view.schedules {
                        if schedule.description == old_payee {
                            schedule.description = new_payee.clone();
                        }
                    }
                }
                self.set_status(StatusMessage::success(format!("Renamed to {}", new_payee)));
            }
            _ => {}
        }
    }
}
