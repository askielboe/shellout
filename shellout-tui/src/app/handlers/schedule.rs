use chrono::NaiveDate;
use rust_decimal::prelude::ToPrimitive;

use crate::action::Action;
use crate::modals::{ConfirmModal, ScheduleEditorModal, TransactionMatcherModal};
use crate::models::Transaction;
use crate::status::StatusMessage;
use crate::write_queue::WriteOp;

use super::super::{ActiveModal, App, Focus};

impl App {
    pub(crate) fn handle_schedule_action(&mut self, action: Action) {
        match action {
            Action::OpenScheduleEditor => {
                let categories = self.load_categories_or_empty();
                let payees = self.load_payees_or_empty();
                self.active_modal = ActiveModal::ScheduleEditor(Box::new(
                    ScheduleEditorModal::new(categories, payees),
                ));
            }
            Action::EditSchedule => {
                let schedule = self
                    .schedule_view
                    .as_ref()
                    .and_then(|sv| sv.selected().cloned());
                if let Some(schedule) = schedule {
                    let categories = self.load_categories_or_empty();
                    let payees = self.load_payees_or_empty();
                    self.active_modal = ActiveModal::ScheduleEditor(Box::new(
                        ScheduleEditorModal::from_schedule(&schedule, categories, payees),
                    ));
                }
            }
            Action::SaveSchedule => {
                self.save_schedule();
            }
            Action::ConfirmDeleteSchedule => {
                if let Some(ref schedule_view) = self.schedule_view
                    && let Some(schedule) = schedule_view.selected()
                {
                    self.active_modal = ActiveModal::Confirm(ConfirmModal::new(
                        "Delete Schedule".into(),
                        format!("Delete \"{}\"?", schedule.description),
                        Action::DeleteSchedule,
                    ));
                }
            }
            Action::DeleteSchedule => {
                if let Some(ref mut schedule_view) = self.schedule_view
                    && let Some(id) = schedule_view.delete_selected()
                {
                    self.enqueue_write(WriteOp::DeleteSchedule { id });
                    self.set_status(StatusMessage::success("Schedule deleted"));
                }
            }
            Action::OpenTransactionMatcher => {
                if let Some(ref schedule_view) = self.schedule_view
                    && let Some(schedule) = schedule_view.selected()
                {
                    let candidates = find_candidate_transactions(
                        &self.all_transactions,
                        schedule,
                        &self.matched_ids_cache,
                        &self.archived_account_names,
                    );
                    self.active_modal = ActiveModal::TransactionMatcher(
                        TransactionMatcherModal::new(schedule.id.clone(), candidates),
                    );
                }
            }
            Action::MatchTransaction(schedule_id, transaction_id) => {
                self.match_transaction(&schedule_id, &transaction_id);
            }
            Action::OpenScheduleEditorFromSuggestion => {
                let suggestion = self
                    .schedule_view
                    .as_ref()
                    .and_then(|sv| sv.selected_suggestion().cloned());
                if let Some(suggestion) = suggestion {
                    let categories = self.load_categories_or_empty();
                    let payees = self.load_payees_or_empty();
                    self.active_modal = ActiveModal::ScheduleEditor(Box::new(
                        ScheduleEditorModal::from_suggestion(&suggestion, categories, payees),
                    ));
                }
            }
            Action::OpenScheduleEditorFromTransaction => {
                let transaction = if self.focus == Focus::CategoryPanel {
                    self.category_panel_selected_transaction().cloned()
                } else {
                    self.selected_transaction().cloned()
                };
                if let Some(transaction) = transaction {
                    let categories = self.load_categories_or_empty();
                    let payees = self.load_payees_or_empty();
                    self.active_modal = ActiveModal::ScheduleEditor(Box::new(
                        ScheduleEditorModal::from_transaction(&transaction, categories, payees),
                    ));
                }
            }
            Action::IgnoreRecurringSuggestion(suggestion_id) => {
                self.ignored_suggestions_cache.insert(suggestion_id.clone());
                self.enqueue_write(WriteOp::IgnoreSuggestion { suggestion_id });
                if let Some(ref mut schedule_view) = self.schedule_view {
                    schedule_view.ignore_selected_suggestion();
                }
                self.set_status(StatusMessage::success("Suggestion ignored"));
            }
            _ => {}
        }
    }

    fn save_schedule(&mut self) {
        let (schedule, is_edit) = {
            let ActiveModal::ScheduleEditor(ref editor) = self.active_modal else {
                return;
            };
            let Some(schedule) = editor.to_scheduled_transaction() else {
                return;
            };
            (schedule, editor.id.is_some())
        };
        self.enqueue_write(WriteOp::SaveSchedule {
            schedule: schedule.clone(),
        });
        if let Some(ref mut schedule_view) = self.schedule_view {
            if is_edit {
                // Update existing schedule in local list
                if let Some(existing) = schedule_view
                    .schedules
                    .iter_mut()
                    .find(|s| s.id == schedule.id)
                {
                    *existing = schedule;
                }
            } else {
                schedule_view.add(schedule);
            }
        }
        self.detect_recurring_suggestions();
        self.set_status(StatusMessage::success("Schedule saved"));
    }

    fn match_transaction(&mut self, schedule_id: &str, transaction_id: &str) {
        self.matched_ids_cache.insert(transaction_id.to_string());

        // Compute what needs to happen to the schedule before borrowing self mutably
        enum ScheduleUpdate {
            Advance(String),
            Delete,
        }
        let update = self.schedule_view.as_ref().and_then(|sv| {
            sv.schedules
                .iter()
                .find(|s| s.id == schedule_id)
                .map(|schedule| {
                    match schedule.recurrence.calculate_next_date(&schedule.next_date) {
                        Some(next_date) => ScheduleUpdate::Advance(next_date),
                        None => ScheduleUpdate::Delete,
                    }
                })
        });

        self.enqueue_write(WriteOp::SaveMatch {
            schedule_id: schedule_id.to_string(),
            transaction_id: transaction_id.to_string(),
        });

        if let Some(update) = update {
            match update {
                ScheduleUpdate::Advance(next_date) => {
                    self.enqueue_write(WriteOp::UpdateNextDate {
                        id: schedule_id.to_string(),
                        next_date: next_date.clone(),
                    });
                    if let Some(ref mut schedule_view) = self.schedule_view {
                        if let Some(schedule) = schedule_view
                            .schedules
                            .iter_mut()
                            .find(|s| s.id == schedule_id)
                        {
                            schedule.next_date = next_date;
                        }
                    }
                }
                ScheduleUpdate::Delete => {
                    self.enqueue_write(WriteOp::DeleteSchedule {
                        id: schedule_id.to_string(),
                    });
                    if let Some(ref mut schedule_view) = self.schedule_view {
                        schedule_view.schedules.retain(|s| s.id != schedule_id);
                    }
                }
            }
        }
        self.set_status(StatusMessage::success("Transaction matched"));
    }
}

/// Filters cached transactions to find candidates for matching against a schedule.
///
/// Applies the same criteria as the database query: excludes already-matched and
/// archived-account transactions, filters by amount tolerance (±10%, min ±1.0),
/// sorts by date proximity to the schedule's next date, and limits to 50 results.
fn find_candidate_transactions(
    all_transactions: &[Transaction],
    schedule: &shellout_core::models::ScheduledTransaction,
    matched_ids: &std::collections::HashSet<String>,
    archived_account_names: &[String],
) -> Vec<Transaction> {
    let amount = schedule.amount.to_f64().unwrap_or(0.0);
    let tolerance = (amount.abs() * 0.1).max(1.0);
    let min_amount = amount - tolerance;
    let max_amount = amount + tolerance;

    let schedule_date = NaiveDate::parse_from_str(&schedule.next_date, "%Y-%m-%d").ok();

    let mut candidates: Vec<_> = all_transactions
        .iter()
        .filter(|t| {
            if matched_ids.contains(&t.id) {
                return false;
            }
            if archived_account_names.contains(&t.account_name) {
                return false;
            }
            let tx_amount = t.amount.to_f64().unwrap_or(0.0);
            (min_amount..=max_amount).contains(&tx_amount)
        })
        .cloned()
        .collect();

    if let Some(sched_date) = schedule_date {
        candidates.sort_by_key(|t| {
            NaiveDate::parse_from_str(&t.date[..10.min(t.date.len())], "%Y-%m-%d")
                .map(|d| (d - sched_date).num_days().unsigned_abs())
                .unwrap_or(u64::MAX)
        });
    }

    candidates.truncate(50);
    candidates
}
