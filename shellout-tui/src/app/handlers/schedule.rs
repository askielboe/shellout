use chrono::NaiveDate;
use color_eyre::Result;
use rust_decimal::prelude::ToPrimitive;

use crate::action::Action;
use crate::modals::{ConfirmModal, ScheduleEditorModal, TransactionMatcherModal};
use crate::models::Transaction;
use crate::status::StatusMessage;

use super::super::{ActiveModal, App, Focus};

impl App {
    pub(crate) fn handle_schedule_action(&mut self, action: Action) -> Result<()> {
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
                self.save_schedule()?;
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
                    self.repo.delete_schedule(&id)?;
                    self.set_status(StatusMessage::success("Schedule deleted"));
                }
            }
            Action::OpenTransactionMatcher => {
                if let Some(ref schedule_view) = self.schedule_view
                    && let Some(schedule) = schedule_view.selected()
                {
                    let matched_ids = self.repo.load_matched_transaction_ids()?;
                    let candidates = find_candidate_transactions(
                        &self.all_transactions,
                        schedule,
                        &matched_ids,
                        &self.archived_account_names,
                    );
                    self.active_modal = ActiveModal::TransactionMatcher(
                        TransactionMatcherModal::new(schedule.id.clone(), candidates),
                    );
                }
            }
            Action::MatchTransaction(schedule_id, transaction_id) => {
                self.match_transaction(&schedule_id, &transaction_id)?;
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
                self.repo.ignore_suggestion(&suggestion_id)?;
                if let Some(ref mut schedule_view) = self.schedule_view {
                    schedule_view.ignore_selected_suggestion();
                }
                self.set_status(StatusMessage::success("Suggestion ignored"));
            }
            _ => {}
        }
        Ok(())
    }

    fn save_schedule(&mut self) -> Result<()> {
        let ActiveModal::ScheduleEditor(ref editor) = self.active_modal else {
            return Ok(());
        };
        let Some(schedule) = editor.to_scheduled_transaction() else {
            return Ok(());
        };
        self.repo.save_schedule(&schedule)?;
        if let Some(ref mut schedule_view) = self.schedule_view {
            if editor.id.is_some() {
                let schedules = self.repo.load_schedules()?;
                schedule_view.refresh(schedules);
            } else {
                schedule_view.add(schedule);
            }
        }
        self.detect_recurring_suggestions();
        self.set_status(StatusMessage::success("Schedule saved"));
        Ok(())
    }

    fn match_transaction(&mut self, schedule_id: &str, transaction_id: &str) -> Result<()> {
        self.repo.save_match(schedule_id, transaction_id)?;

        if let Some(ref schedule_view) = self.schedule_view
            && let Some(schedule) = schedule_view.schedules.iter().find(|s| s.id == schedule_id)
        {
            if let Some(next_date) = schedule.recurrence.calculate_next_date(&schedule.next_date) {
                self.repo.update_next_date(schedule_id, &next_date)?;
            } else {
                self.repo.delete_schedule(schedule_id)?;
            }
        }

        if let Some(ref mut schedule_view) = self.schedule_view {
            let schedules = self.repo.load_schedules()?;
            schedule_view.refresh(schedules);
        }
        self.set_status(StatusMessage::success("Transaction matched"));
        Ok(())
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
