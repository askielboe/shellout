use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use reqwest::blocking::Client;
use rust_decimal::Decimal;
use serde_json::json;

use crate::models::{CategoryTarget, ScheduledTransaction, Transaction};
use crate::repository::Repository;

/// Data-only description of a write operation to be executed in the background.
pub enum WriteOp {
    SetCleared {
        id: String,
        cleared: bool,
    },
    SetNextMonth {
        id: String,
        next_month: bool,
    },
    UpdateUserCategory {
        id: String,
        category: String,
    },
    UpdateUserCategoryBulk {
        ids: Vec<String>,
        category: String,
    },
    SetClearedBulk {
        ids: Vec<String>,
        cleared: bool,
    },
    SetNextMonthBulk {
        ids: Vec<String>,
        next_month: bool,
    },
    RenamePayee {
        old_payee: String,
        new_payee: String,
    },
    RenameCategory {
        old_name: String,
        new_name: String,
    },
    ReassignCategory {
        old_category: String,
        new_category: String,
    },
    UnassignCategory {
        category: String,
    },
    SaveCategoryOrder {
        categories: Vec<String>,
    },
    SetHidden {
        category: String,
        hidden: bool,
    },
    SetIgnored {
        category: String,
        ignored: bool,
    },
    SetInflow {
        category: String,
        is_inflow: bool,
    },
    SaveBudget {
        category: String,
        month: String,
        amount: Decimal,
    },
    DeleteBudget {
        category: String,
        month: String,
    },
    SaveTarget {
        target: CategoryTarget,
    },
    DeleteTarget {
        id: String,
    },
    SetFolded {
        header: String,
        folded: bool,
    },
    SaveSchedule {
        schedule: ScheduledTransaction,
    },
    DeleteSchedule {
        id: String,
    },
    RenameSchedulePayee {
        old_payee: String,
        new_payee: String,
    },
    UpdateNextDate {
        id: String,
        next_date: String,
    },
    SaveMatch {
        schedule_id: String,
        transaction_id: String,
    },
    IgnoreSuggestion {
        suggestion_id: String,
    },
    SetArchived {
        account: String,
        archived: bool,
    },
    SaveAccountOrder {
        accounts: Vec<String>,
    },
    SaveBudgetStartDate {
        date: Option<String>,
    },
    SaveBufferTarget {
        value: Option<String>,
    },
    SetNote {
        id: String,
        notes: Option<String>,
    },
}

impl WriteOp {
    /// Returns a human-readable name for error notification context.
    pub fn display_name(&self) -> &str {
        match self {
            WriteOp::SetCleared { .. } => "Set cleared",
            WriteOp::SetNextMonth { .. } => "Set next month",
            WriteOp::UpdateUserCategory { .. } => "Update category",
            WriteOp::UpdateUserCategoryBulk { .. } => "Bulk update category",
            WriteOp::SetClearedBulk { .. } => "Bulk set cleared",
            WriteOp::SetNextMonthBulk { .. } => "Bulk set next month",
            WriteOp::RenamePayee { .. } => "Rename payee",
            WriteOp::RenameCategory { .. } => "Rename category",
            WriteOp::ReassignCategory { .. } => "Reassign category",
            WriteOp::UnassignCategory { .. } => "Unassign category",
            WriteOp::SaveCategoryOrder { .. } => "Save category order",
            WriteOp::SetHidden { .. } => "Set hidden",
            WriteOp::SetIgnored { .. } => "Set ignored",
            WriteOp::SetInflow { .. } => "Set inflow",
            WriteOp::SaveBudget { .. } => "Save budget",
            WriteOp::DeleteBudget { .. } => "Delete budget",
            WriteOp::SaveTarget { .. } => "Save target",
            WriteOp::DeleteTarget { .. } => "Delete target",
            WriteOp::SetFolded { .. } => "Set folded",
            WriteOp::SaveSchedule { .. } => "Save schedule",
            WriteOp::DeleteSchedule { .. } => "Delete schedule",
            WriteOp::RenameSchedulePayee { .. } => "Rename schedule payee",
            WriteOp::UpdateNextDate { .. } => "Update next date",
            WriteOp::SaveMatch { .. } => "Save match",
            WriteOp::IgnoreSuggestion { .. } => "Ignore suggestion",
            WriteOp::SetArchived { .. } => "Set archived",
            WriteOp::SaveAccountOrder { .. } => "Save account order",
            WriteOp::SaveBudgetStartDate { .. } => "Save budget start date",
            WriteOp::SaveBufferTarget { .. } => "Save buffer target",
            WriteOp::SetNote { .. } => "Set note",
        }
    }
}

/// Error returned from the background writer thread.
pub struct WriteError {
    pub context: String,
    pub message: String,
}

/// Background worker that processes write operations in FIFO order.
pub struct BackgroundWriter {
    op_tx: mpsc::Sender<WriteOp>,
    error_rx: mpsc::Receiver<WriteError>,
    pending: Arc<AtomicUsize>,
}

impl BackgroundWriter {
    /// Creates a new background writer with its own HTTP client and worker thread.
    pub fn new(base_url: String, api_key: String) -> Self {
        let (op_tx, op_rx) = mpsc::channel::<WriteOp>();
        let (error_tx, error_rx) = mpsc::channel::<WriteError>();
        let pending = Arc::new(AtomicUsize::new(0));
        let pending_clone = Arc::clone(&pending);

        std::thread::spawn(move || {
            let client = Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(30))
                .build()
                .expect("failed to build background HTTP client");

            while let Ok(op) = op_rx.recv() {
                let context = op.display_name().to_string();
                if let Err(e) = execute_write(&client, &base_url, &api_key, op) {
                    let _ = error_tx.send(WriteError {
                        context,
                        message: e.to_string(),
                    });
                }
                pending_clone.fetch_sub(1, Ordering::SeqCst);
            }
        });

        Self {
            op_tx,
            error_rx,
            pending,
        }
    }

    /// Enqueues a write operation for background execution.
    pub fn enqueue(&self, op: WriteOp) {
        self.pending.fetch_add(1, Ordering::SeqCst);
        // If send fails (thread panicked), decrement to avoid stuck counter
        if self.op_tx.send(op).is_err() {
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Returns true if there are pending or in-flight write operations.
    pub fn has_pending(&self) -> bool {
        self.pending.load(Ordering::SeqCst) > 0
    }

    /// Drains all available errors from the error channel.
    pub fn drain_errors(&self) -> Vec<WriteError> {
        let mut errors = Vec::new();
        while let Ok(err) = self.error_rx.try_recv() {
            errors.push(err);
        }
        errors
    }
}

/// URL-encode a path segment (same logic as http.rs).
fn urlenc(s: &str) -> String {
    s.replace('%', "%25")
        .replace('/', "%2F")
        .replace('#', "%23")
        .replace('?', "%3F")
        .replace(' ', "%20")
}

fn check_status(resp: &reqwest::blocking::Response) -> color_eyre::Result<()> {
    if resp.status().is_success() {
        return Ok(());
    }
    color_eyre::eyre::bail!("HTTP {} from server", resp.status());
}

/// Executes a single write operation via HTTP. Runs on the background thread.
fn execute_write(
    client: &Client,
    base_url: &str,
    api_key: &str,
    op: WriteOp,
) -> color_eyre::Result<()> {
    match op {
        WriteOp::SetCleared { id, cleared } => {
            let resp = client
                .patch(format!(
                    "{}/api/v1/transactions/{}/cleared",
                    base_url,
                    urlenc(&id)
                ))
                .bearer_auth(api_key)
                .json(&json!({ "cleared": cleared }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SetNextMonth { id, next_month } => {
            let resp = client
                .patch(format!(
                    "{}/api/v1/transactions/{}/next-month",
                    base_url,
                    urlenc(&id)
                ))
                .bearer_auth(api_key)
                .json(&json!({ "next_month": next_month }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::UpdateUserCategory { id, category } => {
            let resp = client
                .patch(format!(
                    "{}/api/v1/transactions/{}/category",
                    base_url,
                    urlenc(&id)
                ))
                .bearer_auth(api_key)
                .json(&json!({ "category": category }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::UpdateUserCategoryBulk { ids, category } => {
            let resp = client
                .post(format!("{}/api/v1/transactions/bulk/category", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "ids": ids, "category": category }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SetClearedBulk { ids, cleared } => {
            let resp = client
                .post(format!("{}/api/v1/transactions/bulk/cleared", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "ids": ids, "cleared": cleared }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SetNextMonthBulk { ids, next_month } => {
            let resp = client
                .post(format!("{}/api/v1/transactions/bulk/next-month", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "ids": ids, "next_month": next_month }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::RenamePayee {
            old_payee,
            new_payee,
        } => {
            let resp = client
                .post(format!("{}/api/v1/transactions/rename-payee", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "old_payee": old_payee, "new_payee": new_payee }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::RenameCategory { old_name, new_name } => {
            let resp = client
                .post(format!("{}/api/v1/categories/rename", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "old_name": old_name, "new_name": new_name }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::ReassignCategory {
            old_category,
            new_category,
        } => {
            let resp = client
                .post(format!("{}/api/v1/categories/reassign", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "old_category": old_category, "new_category": new_category }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::UnassignCategory { category } => {
            let resp = client
                .delete(format!(
                    "{}/api/v1/categories/{}",
                    base_url,
                    urlenc(&category)
                ))
                .bearer_auth(api_key)
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SaveCategoryOrder { categories } => {
            let resp = client
                .put(format!("{}/api/v1/categories/order", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "order": categories }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SetHidden { category, hidden } => {
            let resp = client
                .patch(format!(
                    "{}/api/v1/categories/{}/hidden",
                    base_url,
                    urlenc(&category)
                ))
                .bearer_auth(api_key)
                .json(&json!({ "enabled": hidden }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SetIgnored { category, ignored } => {
            let resp = client
                .patch(format!(
                    "{}/api/v1/categories/{}/ignored",
                    base_url,
                    urlenc(&category)
                ))
                .bearer_auth(api_key)
                .json(&json!({ "enabled": ignored }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SetInflow {
            category,
            is_inflow,
        } => {
            let resp = client
                .patch(format!(
                    "{}/api/v1/categories/{}/inflow",
                    base_url,
                    urlenc(&category)
                ))
                .bearer_auth(api_key)
                .json(&json!({ "enabled": is_inflow }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SaveBudget {
            category,
            month,
            amount,
        } => {
            let resp = client
                .put(format!(
                    "{}/api/v1/budgets/{}/{}",
                    base_url,
                    urlenc(&category),
                    month
                ))
                .bearer_auth(api_key)
                .json(&json!({ "amount": amount.to_string() }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::DeleteBudget { category, month } => {
            let resp = client
                .delete(format!(
                    "{}/api/v1/budgets/{}/{}",
                    base_url,
                    urlenc(&category),
                    month
                ))
                .bearer_auth(api_key)
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SaveTarget { target } => {
            if target.id.is_empty() {
                let resp = client
                    .post(format!("{}/api/v1/targets", base_url))
                    .bearer_auth(api_key)
                    .json(&target)
                    .send()?;
                check_status(&resp)?;
            } else {
                let resp = client
                    .put(format!(
                        "{}/api/v1/targets/{}",
                        base_url,
                        urlenc(&target.id)
                    ))
                    .bearer_auth(api_key)
                    .json(&target)
                    .send()?;
                check_status(&resp)?;
            }
        }
        WriteOp::DeleteTarget { id } => {
            let resp = client
                .delete(format!("{}/api/v1/targets/{}", base_url, urlenc(&id)))
                .bearer_auth(api_key)
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SetFolded { header, folded } => {
            let key = if folded {
                "folded_headers"
            } else {
                "unfolded_headers"
            };
            let resp = client
                .put(format!("{}/api/v1/settings/{}", base_url, key))
                .bearer_auth(api_key)
                .json(&json!({ "value": header }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SaveSchedule { schedule } => {
            let resp = client
                .put(format!(
                    "{}/api/v1/schedules/{}",
                    base_url,
                    urlenc(&schedule.id)
                ))
                .bearer_auth(api_key)
                .json(&schedule)
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::DeleteSchedule { id } => {
            let resp = client
                .delete(format!("{}/api/v1/schedules/{}", base_url, urlenc(&id)))
                .bearer_auth(api_key)
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::RenameSchedulePayee {
            old_payee,
            new_payee,
        } => {
            let resp = client
                .post(format!("{}/api/v1/schedules/rename-payee", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "old_payee": old_payee, "new_payee": new_payee }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::UpdateNextDate { id, next_date } => {
            // Load schedule, update next_date, send full PUT (matches http.rs behavior)
            let resp = client
                .get(format!("{}/api/v1/schedules", base_url))
                .bearer_auth(api_key)
                .send()?;
            check_status(&resp)?;
            let schedules: Vec<ScheduledTransaction> = resp.json()?;
            if let Some(mut schedule) = schedules.into_iter().find(|s| s.id == id) {
                schedule.next_date = next_date;
                let resp = client
                    .put(format!("{}/api/v1/schedules/{}", base_url, urlenc(&id)))
                    .bearer_auth(api_key)
                    .json(&schedule)
                    .send()?;
                check_status(&resp)?;
            }
        }
        WriteOp::SaveMatch {
            schedule_id,
            transaction_id,
        } => {
            let resp = client
                .post(format!(
                    "{}/api/v1/schedules/{}/match/{}",
                    base_url,
                    urlenc(&schedule_id),
                    urlenc(&transaction_id)
                ))
                .bearer_auth(api_key)
                .json(&())
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::IgnoreSuggestion { suggestion_id } => {
            let resp = client
                .post(format!(
                    "{}/api/v1/schedules/suggestions/{}/ignore",
                    base_url,
                    urlenc(&suggestion_id)
                ))
                .bearer_auth(api_key)
                .json(&())
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SetArchived { account, archived } => {
            let resp = client
                .patch(format!(
                    "{}/api/v1/accounts/{}/archived",
                    base_url,
                    urlenc(&account)
                ))
                .bearer_auth(api_key)
                .json(&json!({ "archived": archived }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SaveAccountOrder { accounts } => {
            let resp = client
                .put(format!("{}/api/v1/accounts/order", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "order": accounts }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SaveBudgetStartDate { date } => {
            let resp = client
                .put(format!("{}/api/v1/settings/budget_start_date", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "value": date }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SaveBufferTarget { value } => {
            let resp = client
                .put(format!("{}/api/v1/settings/buffer_target", base_url))
                .bearer_auth(api_key)
                .json(&json!({ "value": value }))
                .send()?;
            check_status(&resp)?;
        }
        WriteOp::SetNote { id, notes } => {
            let resp = client
                .patch(format!(
                    "{}/api/v1/transactions/{}/notes",
                    base_url,
                    urlenc(&id)
                ))
                .bearer_auth(api_key)
                .json(&json!({ "notes": notes }))
                .send()?;
            check_status(&resp)?;
        }
    }
    Ok(())
}

/// Executes a write operation synchronously via the Repository trait.
/// Used as fallback when `BackgroundWriter` is `None` (tests).
pub fn execute_write_via_repo(repo: &dyn Repository, op: WriteOp) -> color_eyre::Result<()> {
    match op {
        WriteOp::SetCleared { id, cleared } => repo.set_cleared(&id, cleared),
        WriteOp::SetNextMonth { id, next_month } => repo.set_next_month(&id, next_month),
        WriteOp::UpdateUserCategory { id, category } => repo.update_user_category(&id, &category),
        WriteOp::UpdateUserCategoryBulk { ids, category } => {
            let refs: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
            repo.update_user_category_bulk(&refs, &category)
        }
        WriteOp::SetClearedBulk { ids, cleared } => {
            let refs: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
            repo.set_cleared_bulk(&refs, cleared)
        }
        WriteOp::SetNextMonthBulk { ids, next_month } => {
            let refs: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
            repo.set_next_month_bulk(&refs, next_month)
        }
        WriteOp::RenamePayee {
            old_payee,
            new_payee,
        } => {
            repo.rename_payee(&old_payee, &new_payee)?;
            Ok(())
        }
        WriteOp::RenameCategory { old_name, new_name } => {
            repo.rename_category(&old_name, &new_name)?;
            Ok(())
        }
        WriteOp::ReassignCategory {
            old_category,
            new_category,
        } => {
            repo.reassign_category(&old_category, &new_category)?;
            Ok(())
        }
        WriteOp::UnassignCategory { category } => {
            repo.unassign_category(&category)?;
            Ok(())
        }
        WriteOp::SaveCategoryOrder { categories } => repo.save_category_order(&categories),
        WriteOp::SetHidden { category, hidden } => repo.set_hidden(&category, hidden),
        WriteOp::SetIgnored { category, ignored } => repo.set_ignored(&category, ignored),
        WriteOp::SetInflow {
            category,
            is_inflow,
        } => repo.set_inflow(&category, is_inflow),
        WriteOp::SaveBudget {
            category,
            month,
            amount,
        } => repo.save_budget(&category, &month, amount),
        WriteOp::DeleteBudget { category, month } => repo.delete_budget(&category, &month),
        WriteOp::SaveTarget { target } => repo.save_target(&target),
        WriteOp::DeleteTarget { id } => repo.delete_target(&id),
        WriteOp::SetFolded { header, folded } => repo.set_folded(&header, folded),
        WriteOp::SaveSchedule { schedule } => repo.save_schedule(&schedule),
        WriteOp::DeleteSchedule { id } => repo.delete_schedule(&id),
        WriteOp::RenameSchedulePayee {
            old_payee,
            new_payee,
        } => {
            repo.rename_schedule_payee(&old_payee, &new_payee)?;
            Ok(())
        }
        WriteOp::UpdateNextDate { id, next_date } => repo.update_next_date(&id, &next_date),
        WriteOp::SaveMatch {
            schedule_id,
            transaction_id,
        } => repo.save_match(&schedule_id, &transaction_id),
        WriteOp::IgnoreSuggestion { suggestion_id } => repo.ignore_suggestion(&suggestion_id),
        WriteOp::SetArchived { account, archived } => repo.set_archived(&account, archived),
        WriteOp::SaveAccountOrder { accounts } => repo.save_order(&accounts),
        WriteOp::SaveBudgetStartDate { date } => repo.save_budget_start_date(date.as_deref()),
        WriteOp::SaveBufferTarget { value } => repo.save_buffer_target(value.as_deref()),
        WriteOp::SetNote { id, notes } => repo.set_notes(&id, notes.as_deref()),
    }
}

/// Data fetched during a background reload.
pub struct ReloadData {
    pub transactions: Vec<Transaction>,
    pub budgets: HashMap<String, HashMap<String, Decimal>>,
    pub targets: Vec<CategoryTarget>,
    pub schedules: Vec<ScheduledTransaction>,
    pub matched_ids: HashSet<String>,
    pub ignored_suggestions: HashSet<String>,
}

/// Result of a background reload's conditional fetch.
pub enum ReloadOutcome {
    /// The server reported no changes since the last reload (HTTP 304); the
    /// existing local state is still current and nothing needs to be applied.
    NotModified,
    /// The server returned fresh data, along with the new `ETag` to send on
    /// the next conditional fetch. Boxed because `ReloadData` is large and
    /// dwarfs the `NotModified` variant.
    Modified {
        data: Box<ReloadData>,
        etag: Option<String>,
    },
}
