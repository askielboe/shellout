use color_eyre::Result;
use rusqlite::Connection;

use crate::action::Action;
use crate::db::{
    delete_scheduled_transaction, get_candidate_transactions, ignore_recurring_suggestion,
    load_scheduled_transactions, save_schedule_match, save_scheduled_transaction,
    update_schedule_next_date,
};
use crate::modals::{ConfirmModal, ScheduleEditorModal, TransactionMatcherModal};

use super::super::{ActiveModal, App};

impl App {
    pub(crate) fn handle_schedule_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::OpenScheduleEditor => {
                let categories = self.load_categories_or_empty();
                let payees = self.load_payees_or_empty();
                self.active_modal =
                    ActiveModal::ScheduleEditor(ScheduleEditorModal::new(categories, payees));
            }
            Action::EditSchedule => {
                if let Some(ref schedule_view) = self.schedule_view {
                    if let Some(schedule) = schedule_view.selected() {
                        let categories = self.load_categories_or_empty();
                        let payees = self.load_payees_or_empty();
                        self.active_modal = ActiveModal::ScheduleEditor(
                            ScheduleEditorModal::from_schedule(schedule, categories, payees),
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
                        let payees = self.load_payees_or_empty();
                        self.active_modal = ActiveModal::ScheduleEditor(
                            ScheduleEditorModal::from_suggestion(suggestion, categories, payees),
                        );
                    }
                }
            }
            Action::OpenScheduleEditorFromTransaction => {
                if let Some(transaction) = self.selected_transaction() {
                    let categories = self.load_categories_or_empty();
                    let payees = self.load_payees_or_empty();
                    self.active_modal = ActiveModal::ScheduleEditor(
                        ScheduleEditorModal::from_transaction(transaction, categories, payees),
                    );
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
                if let Some(next_date) =
                    schedule.recurrence.calculate_next_date(&schedule.next_date)
                {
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
}
