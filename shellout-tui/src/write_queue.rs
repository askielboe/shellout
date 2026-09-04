//! Data-only description of mutations the TUI can dispatch.
//!
//! Originally this module wrapped a background HTTP writer thread that
//! sent ops to the now-deleted `shellout-server` and tracked an
//! `X-Latest-Seq` header for optimistic-reload staleness checks. After
//! Phase 4 it is purely a tagged-union dispatch:
//! `App::enqueue_write(op)` → [`execute_write_via_repo`] → repo trait
//! method. Synchronous, local SQLite, no threads.
//!
//! The enum survives the seq machinery because handlers across the
//! codebase already construct it; collapsing every call site to direct
//! `repo.foo(...)` calls is mechanical churn that would touch ~25
//! handler files for no behaviour change. Keeping the enum keeps the
//! diff focused on what actually died — the HTTP layer.

use rust_decimal::Decimal;

use crate::models::{CategoryTarget, ScheduledTransaction};
use crate::repository::SqliteRepository;

/// Data-only description of a write operation.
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

/// Whether a write changes the data category suggestions are derived from
/// (assigned categories or payee text). When it does, the background suggestion
/// worker's snapshot must be refreshed so in-session categorizations are learned.
pub fn affects_suggestions(op: &WriteOp) -> bool {
    matches!(
        op,
        WriteOp::UpdateUserCategory { .. }
            | WriteOp::UpdateUserCategoryBulk { .. }
            | WriteOp::RenamePayee { .. }
            | WriteOp::RenameCategory { .. }
            | WriteOp::ReassignCategory { .. }
            | WriteOp::UnassignCategory { .. }
    )
}

/// Dispatches a [`WriteOp`] to the underlying repository synchronously.
pub fn execute_write_via_repo(repo: &SqliteRepository, op: WriteOp) -> color_eyre::Result<()> {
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
