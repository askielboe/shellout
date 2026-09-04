mod handlers;
mod keys;
mod mouse;
mod render;
mod suggestions;

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::Duration;

use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout, Rect},
};
use rust_decimal::Decimal;

use crate::action::UndoAction;
use crate::components::schedule::ScheduleSection;
use crate::components::{
    AccountPanel, BudgetView, ColumnVisibility, ScheduleView, SettingsView, TransactionsView,
    ViewSelection,
};
use crate::filter::FilterState;
use crate::history::{NavigationHistory, NavigationSnapshot};
use crate::import_status::ImportState;
use crate::modals::{
    BudgetEditorModal, BulkBudgetPickerModal, CategoryDeletePickerModal, CategoryPickerModal,
    ConfirmModal, ScheduleEditorModal, ScrollableTextModal, SimilarTransactionsModal,
    TargetEditorModal, TextEditorModal, TransactionMatcherModal,
};
use crate::models::{Account, CategoryTarget, ScheduledTransaction, Transaction};
use crate::navigation::ListNavigable;
use crate::notification::{Notification, NotificationQueue};
use crate::recurring::RecurringDetector;
use crate::repository::Repository;
use crate::status::{STATUS_MESSAGE_TIMEOUT_SECS, StatusMessage};
use crate::write_queue::{WriteOp, execute_write_via_repo};

const MIN_PANEL_WIDTH: u16 = 20;
const MAX_PANEL_WIDTH: u16 = 60;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum ViewMode {
    #[default]
    Budget,
    Transactions,
    Schedule,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Focus {
    Accounts,
    #[default]
    Main,
    CategoryPanel,
}

pub(crate) enum ActiveModal {
    None,
    CategoryPicker(CategoryPickerModal),
    TextEditor(TextEditorModal),
    BudgetEditor(BudgetEditorModal),
    BulkBudgetPicker(BulkBudgetPickerModal),
    CategoryDeletePicker(CategoryDeletePickerModal),
    ScheduleEditor(Box<ScheduleEditorModal>),
    TransactionMatcher(TransactionMatcherModal),
    TargetEditor(TargetEditorModal),
    SimilarTransactions(Box<SimilarTransactionsModal>),
    ScrollableText(ScrollableTextModal),
    Confirm(ConfirmModal),
}

#[derive(Clone, Copy, PartialEq)]
enum DragState {
    None,
    LeftPanel,
    RightPanel,
}

#[derive(Default)]
pub struct ComponentAreas {
    pub account_panel: Option<Rect>,
    pub main_view: Option<Rect>,
    pub category_panel: Option<Rect>,
}

pub struct AppConfig {
    pub repo: Box<dyn Repository>,
    pub transactions: Vec<Transaction>,
    pub accounts: Vec<Account>,
    pub archived: Vec<String>,
    pub account_order: Vec<String>,
    pub category_order: Vec<String>,
    pub hidden_categories: Vec<String>,
    pub ignored_categories: Vec<String>,
    pub inflow_categories: Vec<String>,
    pub folded_headers: Vec<String>,
    pub schedules: Vec<ScheduledTransaction>,
    pub panel_sizes: (u16, u16),
    pub budget_start_date: Option<String>,
    pub buffer_target: Option<String>,
    pub last_sync: Option<chrono::DateTime<chrono::Local>>,
    pub matched_ids: HashSet<String>,
    pub ignored_suggestions: HashSet<String>,
}

pub struct App {
    pub(crate) repo: Box<dyn Repository>,
    pub(crate) all_transactions: Vec<Transaction>,
    pub(crate) filtered_indices: Vec<usize>,
    pub(crate) archived_account_names: Vec<String>,
    pub(crate) budget_start_date: Option<String>,
    pub(crate) buffer_target: Option<Decimal>,

    pub(crate) view_mode: ViewMode,
    pub(crate) focus: Focus,
    pub(crate) panel_open: bool,
    pub(crate) category_panel_open: bool,
    pub(crate) hide_cleared: bool,
    pub(crate) transaction_filter: FilterState,

    pub(crate) transactions_view: TransactionsView,
    pub(crate) category_panel_view: TransactionsView,
    pub(crate) account_panel: AccountPanel,
    pub(crate) budget_view: Option<BudgetView>,
    pub(crate) schedule_view: Option<ScheduleView>,
    pub(crate) settings_view: Option<SettingsView>,

    pub(crate) active_modal: ActiveModal,
    pub(crate) category_picker_target_index: Option<usize>,
    /// Snapshot of indices stashed when a bulk category picker opens, so the
    /// `ApplyCategoryBulk` handler still has them after the picker has
    /// replaced any modal that owned the selection (e.g. SimilarTransactions).
    pub(crate) category_picker_bulk_indices: Option<Vec<usize>>,

    left_panel_width: u16,
    right_panel_width: u16,
    drag_state: DragState,
    pub(crate) undo_stack: Vec<UndoAction>,
    pub(crate) redo_stack: Vec<UndoAction>,
    /// The most recent action that can be re-executed with `.` (vim-style
    /// repeat). Set after the action runs; replayed verbatim against whatever
    /// is currently selected. `Repeat` itself is never stored.
    pub(crate) last_repeatable_action: Option<crate::action::Action>,
    pub(crate) pending_nav_key: Option<char>,
    pub(crate) navigation_history: NavigationHistory,
    pub(crate) component_areas: ComponentAreas,
    pub(crate) import_state: ImportState,
    /// Receiver for the Synci fetch result. The worker thread does only the
    /// HTTP round-trip to Synci; importing into the local DB, persisting
    /// account balances, and the UI reload run on the main thread on arrival.
    synci_sync_rx: Option<mpsc::Receiver<color_eyre::Result<crate::synci::SyncData>>>,
    /// Background category-suggestion worker (see `app::suggestions`). The
    /// thread scores the visible uncategorized rows off the UI thread; results
    /// are drained into the view's cache each loop iteration.
    suggestion_req_tx: Option<mpsc::Sender<suggestions::SuggestionRequest>>,
    suggestion_res_rx: Option<mpsc::Receiver<(String, Vec<String>)>>,
    /// Transaction ids whose suggestion has been requested but not yet returned.
    suggestion_pending: HashSet<String>,
    /// Set when the transaction set changed, so the next request reships the
    /// snapshot to the worker.
    suggestion_snapshot_dirty: bool,
    pub(crate) notification_queue: NotificationQueue,
    pub(crate) status_message: StatusMessage,
    pub(crate) matched_ids_cache: HashSet<String>,
    pub(crate) ignored_suggestions_cache: HashSet<String>,
}

impl App {
    pub fn new(config: AppConfig) -> Self {
        let len = config.transactions.len();
        let filtered: Vec<usize> = (0..len).collect();
        let archived_names = config.archived.clone();

        // The category-list state has a single owner: the eagerly-constructed
        // BudgetView (built below). Capture its seeds out of `config` before the
        // struct literal consumes the rest of `config`.
        let seed_category_order = config.category_order;
        let seed_hidden = config.hidden_categories;
        let seed_ignored = config.ignored_categories;
        let seed_inflow = config.inflow_categories;
        let seed_folded = config.folded_headers;
        let seed_schedules = config.schedules.clone();
        let buffer_target = config
            .buffer_target
            .as_deref()
            .and_then(|v| v.parse::<Decimal>().ok());

        let mut s = Self {
            repo: config.repo,
            all_transactions: config.transactions,
            filtered_indices: filtered,
            archived_account_names: archived_names,
            budget_start_date: config.budget_start_date.clone(),
            buffer_target,

            view_mode: ViewMode::Budget,
            focus: Focus::Main,
            panel_open: false,
            category_panel_open: false,
            hide_cleared: false,
            transaction_filter: FilterState::new(),

            transactions_view: TransactionsView::new(len).with_suggestions(),
            category_panel_view: TransactionsView::new(0).with_columns(ColumnVisibility::compact()),
            account_panel: AccountPanel::new(
                config.accounts,
                config.archived,
                config.account_order,
            ),
            budget_view: None,
            schedule_view: Some(ScheduleView::new(config.schedules)),
            settings_view: Some(SettingsView::new(
                config.budget_start_date,
                config.buffer_target,
            )),

            active_modal: ActiveModal::None,
            category_picker_target_index: None,
            category_picker_bulk_indices: None,

            left_panel_width: config.panel_sizes.0,
            right_panel_width: config.panel_sizes.1,
            drag_state: DragState::None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_repeatable_action: None,
            pending_nav_key: None,
            navigation_history: NavigationHistory::new(50),
            component_areas: ComponentAreas::default(),
            import_state: ImportState::with_last_sync(config.last_sync),
            synci_sync_rx: None,
            suggestion_req_tx: None,
            suggestion_res_rx: None,
            suggestion_pending: HashSet::new(),
            suggestion_snapshot_dirty: true,
            notification_queue: NotificationQueue::new(),
            status_message: StatusMessage::default(),
            matched_ids_cache: config.matched_ids,
            ignored_suggestions_cache: config.ignored_suggestions,
        };

        // Build the BudgetView eagerly so it owns the category-list state for
        // the whole App lifetime. load_* borrow `s` mutably, so resolve them
        // before borrowing `s` immutably for BudgetView::new.
        let all_budgets = s.load_all_budgets();
        let targets = s.load_targets();
        let mut budget_view = BudgetView::new(
            &s.all_transactions,
            &s.archived_account_names,
            &s.account_panel.all_accounts(),
            seed_category_order,
            all_budgets,
            seed_hidden,
            seed_ignored,
            seed_inflow,
            seed_folded,
            seed_schedules,
            targets,
            s.budget_start_date.clone(),
        );
        budget_view.buffer_target = s.buffer_target;
        s.budget_view = Some(budget_view);

        s.detect_recurring_suggestions();
        s.update_filter();
        s
    }

    fn detect_recurring_suggestions(&mut self) {
        let schedules = if let Some(ref sv) = self.schedule_view {
            sv.schedules.clone()
        } else {
            return;
        };

        let detector = RecurringDetector::new(
            &self.all_transactions,
            self.matched_ids_cache.clone(),
            &schedules,
            self.ignored_suggestions_cache.clone(),
        );
        let (suggestions, ignored) = detector.detect();

        if let Some(ref mut schedule_view) = self.schedule_view {
            schedule_view.set_suggestions(suggestions, ignored);
        }
    }

    /// Executes a write operation synchronously against the local repository.
    ///
    /// Pre-teardown this dispatched through a BackgroundWriter that fired
    /// HTTP calls to shellout-server with seq-tracked optimistic-reload
    /// staleness checks. With the local SQLite repo, writes are sub-ms
    /// and synchronous; the queue + thread + seq machinery is gone.
    pub(crate) fn enqueue_write(&mut self, op: WriteOp) {
        // Category/payee writes change what suggestions are derived from, so the
        // worker's snapshot must refresh (idempotent: many edits coalesce into a
        // single reclone on the next settled selection).
        if crate::write_queue::affects_suggestions(&op) {
            self.invalidate_suggestion_snapshot();
        }
        if let Err(e) = execute_write_via_repo(self.repo.as_ref(), op) {
            self.notify_error("Write failed", e);
        }
    }

    /// Re-reads the transaction list from the local DB and pushes it into the
    /// dependent views. Called after a Synci import lands new rows; the other
    /// per-row tables (budgets, schedules, targets) are unchanged by an
    /// import, so this only touches what actually moved.
    fn reload_after_import(&mut self) {
        let selected_id = self.selected_transaction().map(|t| t.id.clone());
        let scroll_offset = self.transactions_view.scroll_offset();

        let new_transactions = match self.repo.load_transactions() {
            Ok(t) => t,
            Err(e) => {
                self.notify_error("Reload after import", e);
                return;
            }
        };

        self.all_transactions = new_transactions;
        self.invalidate_suggestion_snapshot();
        let len = self.all_transactions.len();
        self.filtered_indices = (0..len).collect();
        self.transactions_view.update_count(len);
        self.refresh_transaction_sort();
        self.update_filter();
        self.detect_recurring_suggestions();
        self.restore_transaction_selection(selected_id, scroll_offset);
    }

    /// Re-selects the transaction with the given id after the list has been
    /// rebuilt, restoring the prior scroll offset. Keeps the user in place
    /// instead of snapping the selection back to the top. No-op if the
    /// transaction is gone or nothing was selected.
    fn restore_transaction_selection(&mut self, selected_id: Option<String>, scroll_offset: usize) {
        let Some(id) = selected_id else {
            return;
        };
        let Some(all_idx) = self.all_transactions.iter().position(|t| t.id == id) else {
            return;
        };
        let Some(filtered_pos) = self.filtered_indices.iter().position(|&i| i == all_idx) else {
            return;
        };
        if let Some(display_row) = self
            .transactions_view
            .find_display_row_for_filtered_pos(filtered_pos)
        {
            self.transactions_view.select(display_row);
            let max_offset = self.transactions_view.item_count().saturating_sub(1);
            self.transactions_view
                .set_scroll_offset(scroll_offset.min(max_offset));
        }
    }

    /// Derives unique categories from in-memory transactions + category_order.
    pub(crate) fn derived_categories(&self) -> Vec<String> {
        let mut categories: Vec<String> = self
            .all_transactions
            .iter()
            .map(|t| t.display_category().to_string())
            .collect();
        // Include categories from category_order that may not have transactions
        if let Some(ref budget) = self.budget_view {
            for cat in &budget.category_order {
                if !cat.starts_with("---") {
                    categories.push(cat.clone());
                }
            }
        }
        categories.sort();
        categories.dedup();
        categories
    }

    /// Derives unique payees from in-memory transactions.
    pub(crate) fn derived_payees(&self) -> Vec<String> {
        let mut payees: Vec<String> = self
            .all_transactions
            .iter()
            .map(|t| t.description.clone())
            .collect();
        payees.sort();
        payees.dedup();
        payees
    }

    pub(crate) fn update_filter(&mut self) {
        if self.account_panel.is_budget_selected() {
            self.view_mode = ViewMode::Budget;
            let all_budgets = self.load_all_budgets();
            let schedules = self
                .schedule_view
                .as_ref()
                .map(|sv| sv.schedules.clone())
                .unwrap_or_default();
            let targets = self.load_targets();
            if let Some(ref mut bv) = self.budget_view {
                bv.refresh_data(
                    &self.all_transactions,
                    &self.archived_account_names,
                    &self.account_panel.all_accounts(),
                    all_budgets,
                    schedules,
                    targets,
                    self.budget_start_date.clone(),
                );
            }
        } else if self.account_panel.is_schedule_selected() {
            self.view_mode = ViewMode::Schedule;
            self.close_category_panel();
        } else if self.account_panel.is_settings_selected() {
            self.view_mode = ViewMode::Settings;
            self.close_category_panel();
        } else {
            self.view_mode = ViewMode::Transactions;
            self.close_category_panel();

            let account_filter = self.account_panel.selected_account();
            let hide_cleared = self.hide_cleared;

            // First apply account and cleared filters
            let base_indices: Vec<usize> = self
                .all_transactions
                .iter()
                .enumerate()
                .filter(|(_, t)| account_filter.is_none_or(|a| t.account_name == a))
                .filter(|(_, t)| !hide_cleared || !t.cleared)
                .map(|(i, _)| i)
                .collect();

            // Then apply text filter if active
            if self.transaction_filter.has_filter() {
                let transactions: Vec<_> = base_indices
                    .iter()
                    .filter_map(|&i| self.all_transactions.get(i).map(|t| (i, t)))
                    .collect();
                let filtered = self
                    .transaction_filter
                    .filter_indices(&transactions, |(_, t)| {
                        format!("{} {} {}", t.description, t.display_category(), t.amount)
                    });
                self.filtered_indices = filtered
                    .into_iter()
                    .filter_map(|i| transactions.get(i).map(|(idx, _)| *idx))
                    .collect();
            } else {
                self.filtered_indices = base_indices;
            }

            self.transactions_view
                .update_count(self.filtered_indices.len());
            self.refresh_transaction_sort();
        }
    }

    pub(crate) fn refresh_transaction_sort(&mut self) {
        let visible: Vec<&Transaction> = self
            .filtered_indices
            .iter()
            .filter_map(|&i| self.all_transactions.get(i))
            .collect();
        self.transactions_view.update_sorted_indices(&visible);
    }

    /// Unwraps a Result, warning on error and returning default.
    fn unwrap_or_warn<T: Default, E: std::fmt::Display>(
        &mut self,
        result: Result<T, E>,
        context: &str,
    ) -> T {
        match result {
            Ok(value) => value,
            Err(e) => {
                self.notify_warning(format!("{}: {}", context, e));
                T::default()
            }
        }
    }

    pub(crate) fn load_all_budgets(&mut self) -> HashMap<String, HashMap<String, Decimal>> {
        let result = self.repo.load_all_budgets();
        self.unwrap_or_warn(result, "Failed to load budgets")
    }

    pub(crate) fn load_targets(&mut self) -> Vec<CategoryTarget> {
        let result = self.repo.load_targets();
        self.unwrap_or_warn(result, "Failed to load targets")
    }

    pub(crate) fn reload_budgets(&mut self) {
        let all_budgets = self.load_all_budgets();
        if let Some(ref mut budget) = self.budget_view {
            budget.update_budgets(
                all_budgets,
                &self.all_transactions,
                &self.archived_account_names,
            );
        }
    }

    pub(crate) fn save_category_order(&mut self) {
        let Some(categories) = self.budget_view.as_ref().map(|b| b.category_order.clone()) else {
            return;
        };
        self.enqueue_write(WriteOp::SaveCategoryOrder { categories });
    }

    pub(crate) fn save_hidden_category(&mut self, category: &str, hidden: bool) {
        self.enqueue_write(WriteOp::SetHidden {
            category: category.to_string(),
            hidden,
        });
    }

    pub(crate) fn save_ignored_category(&mut self, category: &str, ignored: bool) {
        self.enqueue_write(WriteOp::SetIgnored {
            category: category.to_string(),
            ignored,
        });
    }

    pub(crate) fn save_folded_header(&mut self, header: &str, folded: bool) {
        self.enqueue_write(WriteOp::SetFolded {
            header: header.to_string(),
            folded,
        });
    }

    pub(crate) fn save_inflow_category(&mut self, category: &str, is_inflow: bool) {
        self.enqueue_write(WriteOp::SetInflow {
            category: category.to_string(),
            is_inflow,
        });
    }

    pub(crate) fn selected_transaction(&self) -> Option<&Transaction> {
        self.transactions_view
            .selected_index()
            .and_then(|display_idx| self.transactions_view.sorted_index(display_idx))
            .and_then(|filtered_idx| self.filtered_indices.get(filtered_idx))
            .map(|&idx| &self.all_transactions[idx])
    }

    pub(crate) fn selected_transaction_mut(&mut self) -> Option<&mut Transaction> {
        let actual_idx = self
            .transactions_view
            .selected_index()
            .and_then(|display_idx| self.transactions_view.sorted_index(display_idx))
            .and_then(|filtered_idx| self.filtered_indices.get(filtered_idx).copied());
        actual_idx.map(|idx| &mut self.all_transactions[idx])
    }

    /// Returns the index in `all_transactions` of the currently selected transaction.
    pub(crate) fn selected_transaction_all_idx(&self) -> Option<usize> {
        self.transactions_view
            .selected_index()
            .and_then(|display_idx| self.transactions_view.sorted_index(display_idx))
            .and_then(|filtered_idx| self.filtered_indices.get(filtered_idx).copied())
    }

    /// The display row that currently shows the transaction at the given
    /// `all_transactions` index, or `None` if it is filtered out.
    pub(crate) fn display_row_for_all_idx(&self, all_idx: usize) -> Option<usize> {
        let filtered_pos = self.filtered_indices.iter().position(|&i| i == all_idx)?;
        self.transactions_view
            .find_display_row_for_filtered_pos(filtered_pos)
    }

    /// Selects the transaction at the given `all_transactions` index.
    /// Centers the view on the selected transaction.
    pub(crate) fn select_transaction_by_all_idx(&mut self, all_idx: usize) {
        if let Some(display_row) = self.display_row_for_all_idx(all_idx) {
            self.transactions_view.select(display_row);
            self.transactions_view.center();
        }
    }

    pub(crate) fn get_selected_all_indices(&self) -> Vec<usize> {
        if let ActiveModal::SimilarTransactions(modal) = &self.active_modal {
            return modal.selected_global_indices();
        }
        if self.focus == Focus::CategoryPanel {
            if let Some((start, end)) = self.category_panel_view.selected_range() {
                let panel_indices = self.category_panel_transaction_indices();
                (start..=end)
                    .filter_map(|i| panel_indices.get(i).copied())
                    .collect()
            } else {
                vec![]
            }
        } else if let Some((start, end)) = self.transactions_view.selected_range() {
            (start..=end)
                .filter_map(|display_idx| self.transactions_view.sorted_index(display_idx))
                .filter_map(|filtered_idx| self.filtered_indices.get(filtered_idx).copied())
                .collect()
        } else {
            vec![]
        }
    }

    fn category_panel_transaction_indices(&self) -> Vec<usize> {
        let Some(ref budget) = self.budget_view else {
            return vec![];
        };
        let Some(category) = budget.selected_category() else {
            return vec![];
        };
        let month = budget.selected_month();

        self.all_transactions
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                if self.archived_account_names.contains(&t.account_name) {
                    return false;
                }
                if t.display_category() != category {
                    return false;
                }
                // Show transactions that count toward this month's budget
                if t.effective_month() == month {
                    return true;
                }
                // Also show transactions dated in this month but moved to next month
                if t.next_month && t.date.get(0..7) == Some(month) {
                    return true;
                }
                false
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    pub(crate) fn category_panel_transactions(&self) -> Vec<&Transaction> {
        self.category_panel_transaction_indices()
            .into_iter()
            .map(|idx| &self.all_transactions[idx])
            .collect()
    }

    pub(crate) fn category_panel_selected_transaction(&self) -> Option<&Transaction> {
        let selected = self.category_panel_view.selected_index()?;
        self.category_panel_transactions().get(selected).copied()
    }

    pub(crate) fn category_panel_selected_transaction_mut(&mut self) -> Option<&mut Transaction> {
        let budget = self.budget_view.as_ref()?;
        let category = budget.selected_category()?;
        let month = budget.selected_month();
        let selected = self.category_panel_view.selected_index()?;

        self.all_transactions
            .iter_mut()
            .filter(|t| {
                if self.archived_account_names.contains(&t.account_name) {
                    return false;
                }
                if t.display_category() != category {
                    return false;
                }
                // Show transactions that count toward this month's budget
                if t.effective_month() == month {
                    return true;
                }
                // Also show transactions dated in this month but moved to next month
                if t.next_month && t.date.get(0..7) == Some(month) {
                    return true;
                }
                false
            })
            .nth(selected)
    }

    pub(crate) fn reset_category_panel(&mut self) {
        let count = self.category_panel_transactions().len();
        self.category_panel_view.update_count(count);
        if count == 0 && self.focus == Focus::CategoryPanel {
            self.focus = Focus::Main;
        }
    }

    pub(crate) fn close_category_panel(&mut self) {
        self.category_panel_open = false;
        if self.focus == Focus::CategoryPanel {
            self.focus = Focus::Main;
        }
    }

    pub(crate) fn toggle_panel(&mut self) {
        self.panel_open = !self.panel_open;
        self.focus = if self.panel_open {
            Focus::Accounts
        } else {
            Focus::Main
        };
    }

    /// Set a status message to display in the footer.
    pub(crate) fn set_status(&mut self, message: StatusMessage) {
        self.status_message = message;
    }

    /// Clear the status message if it has expired.
    pub(crate) fn clear_expired_status(&mut self) {
        if self.status_message.is_expired(STATUS_MESSAGE_TIMEOUT_SECS) {
            self.status_message = StatusMessage::None;
        }
    }

    pub(crate) fn capture_navigation_snapshot(&self) -> NavigationSnapshot {
        let (
            schedule_section,
            schedule_selected,
            schedule_offset,
            schedule_suggestions_selected,
            schedule_suggestions_offset,
        ) = if let Some(ref sv) = self.schedule_view {
            (
                sv.section,
                sv.selected_schedule_index(),
                sv.schedule_offset(),
                sv.selected_suggestion_index(),
                sv.suggestion_offset(),
            )
        } else {
            (ScheduleSection::Schedules, None, 0, None, 0)
        };

        let (budget_month, budget_category_idx, budget_category_offset) =
            if let Some(ref bv) = self.budget_view {
                (
                    Some(bv.selected_month().to_string()),
                    bv.table_state.selected(),
                    bv.table_state.offset(),
                )
            } else {
                (None, None, 0)
            };

        NavigationSnapshot {
            view_mode: self.view_mode,
            focus: self.focus,
            category_panel_open: self.category_panel_open,
            selected_account: self.account_panel.selected_account().map(|s| s.to_string()),
            transaction_selected: self.transactions_view.selected_index(),
            transaction_offset: self.transactions_view.scroll_offset(),
            budget_month,
            budget_category_idx,
            budget_category_offset,
            budget_detail_selected: self.category_panel_view.selected_index(),
            budget_detail_scroll: self.category_panel_view.scroll_offset(),
            schedule_section,
            schedule_selected,
            schedule_offset,
            schedule_suggestions_selected,
            schedule_suggestions_offset,
        }
    }

    pub(crate) fn restore_navigation_snapshot(&mut self, snapshot: &NavigationSnapshot) {
        if let Some(ref account) = snapshot.selected_account {
            self.account_panel.select_account_by_name(account);
        } else {
            let view = match snapshot.view_mode {
                ViewMode::Transactions => ViewSelection::Transactions,
                ViewMode::Budget => ViewSelection::Budget,
                ViewMode::Schedule => ViewSelection::Schedule,
                ViewMode::Settings => ViewSelection::Settings,
            };
            self.account_panel.select_view(view);
        }

        self.update_filter();

        self.view_mode = snapshot.view_mode;
        self.focus = snapshot.focus;
        self.category_panel_open = snapshot.category_panel_open;

        if let Some(idx) = snapshot.transaction_selected {
            self.transactions_view.select(idx);
        }
        self.transactions_view
            .set_scroll_offset(snapshot.transaction_offset);

        if let Some(ref bv_month) = snapshot.budget_month
            && let Some(ref mut bv) = self.budget_view
        {
            bv.go_to_month(
                bv_month,
                &self.all_transactions,
                &self.archived_account_names,
            );
            if let Some(idx) = snapshot.budget_category_idx {
                bv.table_state.select(Some(idx));
                *bv.table_state.offset_mut() = snapshot.budget_category_offset;
            }
        }

        if let Some(idx) = snapshot.budget_detail_selected {
            self.category_panel_view.select(idx);
        }
        self.category_panel_view
            .set_scroll_offset(snapshot.budget_detail_scroll);

        if let Some(ref mut sv) = self.schedule_view {
            sv.restore_state(
                snapshot.schedule_section,
                snapshot.schedule_selected,
                snapshot.schedule_offset,
                snapshot.schedule_suggestions_selected,
                snapshot.schedule_suggestions_offset,
            );
        }
    }

    pub(crate) fn push_navigation_state(&mut self) {
        let snapshot = self.capture_navigation_snapshot();
        self.navigation_history.push(snapshot);
    }

    pub fn run(mut self, mut terminal: DefaultTerminal) -> Result<()> {
        loop {
            terminal.draw(|frame| self.draw(frame))?;

            self.poll_sync();
            self.poll_suggestions();
            self.request_visible_suggestions();
            self.notification_queue.tick();
            self.clear_expired_status();

            if event::poll(Duration::from_millis(100))? {
                let term_size = terminal.size()?;
                match event::read()? {
                    Event::Mouse(mouse) => {
                        self.handle_mouse(mouse, term_size.width);
                    }
                    Event::Key(key) => {
                        if key.kind != KeyEventKind::Press {
                            continue;
                        }

                        if !matches!(self.active_modal, ActiveModal::None) {
                            if self.handle_modal_key(key)? {
                                break;
                            }
                            continue;
                        }

                        if key.code == KeyCode::Char('e')
                            && key.modifiers.contains(KeyModifiers::CONTROL)
                        {
                            self.toggle_panel();
                            continue;
                        }

                        if key.code == KeyCode::Char('s')
                            && key.modifiers.contains(KeyModifiers::CONTROL)
                        {
                            self.trigger_sync();
                            continue;
                        }

                        let in_input_field = self.view_mode == ViewMode::Settings
                            && self
                                .settings_view
                                .as_ref()
                                .is_some_and(|s| s.editing_key.is_some());
                        if !in_input_field && key.modifiers.contains(KeyModifiers::CONTROL) {
                            // Ctrl+1/2/3/4 switch views, leaving bare digits free
                            // to approve inline category suggestions (handled
                            // per-view in handle_transactions_key). This relies on
                            // the Kitty keyboard protocol (negotiated in tui.rs) to
                            // disambiguate Ctrl+digit from a bare digit: supporting
                            // terminals deliver Char('1') + CONTROL here. (Alt is
                            // unusable on macOS, where Option composes a glyph
                            // before the app sees any key event.)
                            let view = match key.code {
                                KeyCode::Char('1') => Some(ViewSelection::Budget),
                                KeyCode::Char('2') => Some(ViewSelection::Transactions),
                                KeyCode::Char('3') => Some(ViewSelection::Schedule),
                                KeyCode::Char('4') => Some(ViewSelection::Settings),
                                _ => None,
                            };
                            if let Some(v) = view {
                                self.account_panel.select_view(v);
                                self.update_filter();
                                self.focus = Focus::Main;
                                continue;
                            }
                        }

                        let action = self.map_key_to_action(key);
                        if self.handle_action(action)? {
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Checks the Synci-fetch worker for completion. On success, imports the
    /// returned transactions into the local DB, persists the per-account
    /// balances, and reloads. The import is synchronous on the main thread —
    /// only the HTTP fetch was backgrounded.
    fn poll_sync(&mut self) {
        let Some(ref rx) = self.synci_sync_rx else {
            return;
        };
        let received = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.import_state
                    .set_error("Sync thread disconnected".to_string());
                self.synci_sync_rx = None;
                return;
            }
        };
        self.synci_sync_rx = None;

        let data = match received {
            Ok(data) => data,
            Err(e) => {
                self.import_state.set_error(e.to_string());
                return;
            }
        };

        // Import transactions + persist account balances synchronously. SQLite
        // writes against a local file are sub-ms per row; even thousands of rows
        // complete before the next render tick.
        let db_path = match self.repo_db_path() {
            Some(p) => p,
            None => {
                self.import_state
                    .set_error("Could not resolve local DB path".to_string());
                return;
            }
        };
        let imported = match (|| -> color_eyre::Result<usize> {
            let conn = rusqlite::Connection::open(&db_path)?;
            let (imported, _skipped) =
                shellout_core::db::import_transactions(&conn, &data.transactions_json)
                    .map_err(|e| color_eyre::eyre::eyre!("{e}"))?;
            shellout_core::db::save_account_balances(&conn, &data.accounts)
                .map_err(|e| color_eyre::eyre::eyre!("{e}"))?;
            Ok(imported)
        })() {
            Ok(n) => n,
            Err(e) => {
                self.import_state.set_error(e.to_string());
                return;
            }
        };

        self.import_state.set_success(imported);
        if let Some(ts) = self.import_state.last_sync {
            let _ = self.repo.save_last_sync(ts);
        }
        // Refresh in-memory accounts so balance-derived views (net worth) pick
        // up the new balances on their next recompute.
        if let Ok(accounts) = self.repo.load_accounts() {
            self.account_panel.update_balances(&accounts);
        }
        self.reload_after_import();
    }

    /// Resolves the DB path from the local config. Used by `poll_sync`
    /// to open a side connection for the import.
    fn repo_db_path(&self) -> Option<std::path::PathBuf> {
        crate::config::LocalConfig::load().ok()?.db_path().ok()
    }

    /// Adds an error notification with context.
    pub fn notify_error(&mut self, context: &str, error: impl std::fmt::Display) {
        self.notification_queue
            .push(Notification::error_with_context(context, error));
    }

    /// Adds a warning notification.
    pub fn notify_warning(&mut self, message: impl Into<String>) {
        self.notification_queue.push(Notification::warning(message));
    }

    /// Triggers a Synci bank fetch in the background.
    ///
    /// The worker thread does only the HTTP round-trip to the Synci API (which
    /// takes seconds, so backgrounding matters). The result is imported
    /// synchronously on the main thread in [`poll_sync`] — local SQLite writes
    /// complete well within a render tick.
    fn trigger_sync(&mut self) {
        if self.import_state.is_syncing() {
            return;
        }

        let token = match self.repo.load_synci_token() {
            Ok(Some(t)) => t,
            Ok(None) => {
                self.import_state
                    .set_error("Synci token not configured".to_string());
                return;
            }
            Err(e) => {
                self.import_state.set_error(e.to_string());
                return;
            }
        };

        // Determine the import cutover. On the first Synci sync over pre-existing
        // (e.g. previously imported) data, pin it to the newest existing transaction
        // so the historical overlap isn't re-imported under Synci's different
        // IDs. Persisted, so it stays fixed and doesn't affect later syncs.
        let import_after = match self.repo.load_synci_import_after() {
            Ok(Some(d)) => Some(d),
            Ok(None) => {
                let newest = self
                    .all_transactions
                    .iter()
                    .map(|t| t.date.get(..10).unwrap_or(t.date.as_str()).to_string())
                    .max();
                if let Some(ref d) = newest {
                    let _ = self.repo.save_synci_import_after(Some(d));
                }
                newest
            }
            Err(e) => {
                self.import_state.set_error(e.to_string());
                return;
            }
        };

        let exclude = self.repo.load_synci_exclude_accounts().unwrap_or_default();

        self.import_state.set_syncing();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = crate::synci::fetch(&token, import_after.as_deref(), &exclude)
                .map_err(|e| color_eyre::eyre::eyre!("Synci fetch failed: {}", e));
            let _ = tx.send(result);
        });
        self.synci_sync_rx = Some(rx);
    }

    fn draw(&mut self, frame: &mut Frame) {
        self.component_areas = ComponentAreas::default();
        let area = frame.area();
        let main_layout = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).split(area);

        match self.view_mode {
            ViewMode::Transactions => {
                if self.panel_open {
                    let h_layout = Layout::horizontal([
                        Constraint::Length(self.left_panel_width),
                        Constraint::Min(0),
                    ])
                    .split(main_layout[0]);
                    self.render_account_panel(frame, h_layout[0]);
                    self.render_transactions(frame, h_layout[1]);
                } else {
                    self.render_transactions(frame, main_layout[0]);
                }
            }
            ViewMode::Budget => match (self.panel_open, self.category_panel_open) {
                (true, true) => {
                    let h_layout = Layout::horizontal([
                        Constraint::Length(self.left_panel_width),
                        Constraint::Min(0),
                        Constraint::Length(self.right_panel_width),
                    ])
                    .split(main_layout[0]);
                    self.render_account_panel(frame, h_layout[0]);
                    self.render_budget(frame, h_layout[1]);
                    self.render_category_detail(frame, h_layout[2]);
                }
                (true, false) => {
                    let h_layout = Layout::horizontal([
                        Constraint::Length(self.left_panel_width),
                        Constraint::Min(0),
                    ])
                    .split(main_layout[0]);
                    self.render_account_panel(frame, h_layout[0]);
                    self.render_budget(frame, h_layout[1]);
                }
                (false, true) => {
                    let h_layout = Layout::horizontal([
                        Constraint::Min(0),
                        Constraint::Length(self.right_panel_width),
                    ])
                    .split(main_layout[0]);
                    self.render_budget(frame, h_layout[0]);
                    self.render_category_detail(frame, h_layout[1]);
                }
                (false, false) => {
                    self.render_budget(frame, main_layout[0]);
                }
            },
            ViewMode::Schedule => {
                if self.panel_open {
                    let h_layout = Layout::horizontal([
                        Constraint::Length(self.left_panel_width),
                        Constraint::Min(0),
                    ])
                    .split(main_layout[0]);
                    self.render_account_panel(frame, h_layout[0]);
                    self.render_schedule(frame, h_layout[1]);
                } else {
                    self.render_schedule(frame, main_layout[0]);
                }
            }
            ViewMode::Settings => {
                if self.panel_open {
                    let h_layout = Layout::horizontal([
                        Constraint::Length(self.left_panel_width),
                        Constraint::Min(0),
                    ])
                    .split(main_layout[0]);
                    self.render_account_panel(frame, h_layout[0]);
                    self.render_settings(frame, h_layout[1]);
                } else {
                    self.render_settings(frame, main_layout[0]);
                }
            }
        }

        self.render_footer(frame, main_layout[1]);
        self.render_modal(frame, area);
    }
}

pub(crate) fn dummy_state() -> crate::state::AppState {
    crate::state::AppState::new(vec![])
}

pub(crate) fn create_temp_state(
    transactions: &[Transaction],
    filtered: &[usize],
) -> crate::state::AppState {
    let mut state = crate::state::AppState::new(transactions.to_vec());
    state.filtered_indices = filtered.to_vec();
    state
}

#[cfg(test)]
mod tests;
