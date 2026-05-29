mod handlers;
mod keys;
mod mouse;
mod render;

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::{Duration, Instant};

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
use crate::sync::SyncState;
use crate::write_queue::{
    BackgroundWriter, ReloadData, ReloadOutcome, WriteOp, execute_write_via_repo, parse_latest_seq,
};

const MIN_PANEL_WIDTH: u16 = 20;
const MAX_PANEL_WIDTH: u16 = 60;
const SERVER_POLL_SECS: u64 = 30;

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
    pub writer: Option<BackgroundWriter>,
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
    pub(crate) sync_state: SyncState,
    last_server_poll: Instant,
    spiir_sync_rx: Option<std::sync::mpsc::Receiver<color_eyre::Result<usize>>>,
    pub(crate) notification_queue: NotificationQueue,
    pub(crate) status_message: StatusMessage,
    writer: Option<BackgroundWriter>,
    reload_rx: Option<mpsc::Receiver<color_eyre::Result<ReloadOutcome>>>,
    /// `ETag` from the last successful reload, sent as `If-None-Match` on the
    /// next poll so the server can answer `304` when nothing has changed.
    last_reload_etag: Option<String>,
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

            transactions_view: TransactionsView::new(len),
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
            sync_state: SyncState::with_last_sync(config.last_sync),
            last_server_poll: Instant::now(),
            spiir_sync_rx: None,
            notification_queue: NotificationQueue::new(),
            status_message: StatusMessage::default(),
            writer: config.writer,
            reload_rx: None,
            last_reload_etag: None,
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

    /// Enqueues a write operation for background execution.
    /// Falls back to synchronous execution when no BackgroundWriter is available (tests).
    pub(crate) fn enqueue_write(&mut self, op: WriteOp) {
        if let Some(ref writer) = self.writer {
            writer.enqueue(op);
        } else if let Err(e) = execute_write_via_repo(self.repo.as_ref(), op) {
            self.notify_error("Write failed", e);
        }
    }

    /// Drains errors from the background writer and pushes them as notifications.
    fn drain_write_errors(&mut self) {
        if let Some(ref writer) = self.writer {
            for err in writer.drain_errors() {
                self.notification_queue
                    .push(Notification::error_with_context(&err.context, err.message));
            }
        }
    }

    /// Triggers a background reload of all data from the server.
    /// Skips if writes are pending or a reload is already in-flight.
    fn trigger_background_reload(&mut self) {
        // Don't reload while writes are in-flight (would overwrite optimistic state)
        if self.writer.as_ref().is_some_and(|w| w.has_pending()) {
            return;
        }
        // Don't start another reload if one is already in-flight
        if self.reload_rx.is_some() {
            return;
        }

        let server_config = self.repo.load_server_config().ok().flatten();
        let Some((url, api_key)) = server_config else {
            return;
        };

        let prev_etag = self.last_reload_etag.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = (|| -> color_eyre::Result<ReloadOutcome> {
                let client = reqwest::blocking::Client::builder()
                    .connect_timeout(Duration::from_secs(5))
                    .timeout(Duration::from_secs(30))
                    .build()?;

                // Conditional fetch of the transactions endpoint acts as the
                // change probe: its ETag tracks the server's global changeset
                // sequence, so a 304 means nothing changed anywhere and the
                // whole reload can be skipped.
                let mut req = client
                    .get(format!("{}/api/v1/transactions", url))
                    .bearer_auth(&api_key);
                if let Some(ref tag) = prev_etag {
                    req = req.header(reqwest::header::IF_NONE_MATCH, tag);
                }
                let resp = req.send()?;
                if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
                    return Ok(ReloadOutcome::NotModified);
                }
                if !resp.status().is_success() {
                    color_eyre::eyre::bail!("HTTP {}", resp.status());
                }
                let etag = resp
                    .headers()
                    .get(reqwest::header::ETAG)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string());
                // Capture the server's seq AT the moment the transactions
                // snapshot was taken — this is the happens-before token used
                // by check_reload_complete to detect a race against writes.
                let snapshot_seq = parse_latest_seq(&resp);
                let transactions: Vec<Transaction> = resp.json()?;

                let get = |path: &str| -> color_eyre::Result<reqwest::blocking::Response> {
                    let resp = client
                        .get(format!("{}{}", url, path))
                        .bearer_auth(&api_key)
                        .send()?;
                    if !resp.status().is_success() {
                        color_eyre::eyre::bail!("HTTP {}", resp.status());
                    }
                    Ok(resp)
                };

                let budgets: HashMap<String, HashMap<String, Decimal>> =
                    get("/api/v1/budgets")?.json()?;
                let targets: Vec<CategoryTarget> = get("/api/v1/targets")?.json()?;
                let schedules: Vec<ScheduledTransaction> = get("/api/v1/schedules")?.json()?;
                let matched_ids: HashSet<String> = get("/api/v1/schedules/matched")?.json()?;
                let ignored_suggestions: HashSet<String> =
                    get("/api/v1/schedules/ignored")?.json()?;

                Ok(ReloadOutcome::Modified {
                    data: Box::new(ReloadData {
                        transactions,
                        budgets,
                        targets,
                        schedules,
                        matched_ids,
                        ignored_suggestions,
                    }),
                    etag,
                    snapshot_seq,
                })
            })();
            let _ = tx.send(result);
        });

        self.reload_rx = Some(rx);
    }

    /// Returns the highest server seq this client has seen acked from one of
    /// its own writes (0 if no writer or no writes yet).
    pub(crate) fn latest_acked_seq(&self) -> i64 {
        self.writer.as_ref().map_or(0, |w| w.latest_acked_seq())
    }

    /// Decides whether a reload snapshot taken at `snapshot_seq` can be safely
    /// applied without clobbering optimistic state.
    ///
    /// The server's `seq` counter is monotonic and is incremented atomically
    /// with every committed write. If `snapshot_seq < latest_acked_seq`, the
    /// snapshot was captured before a write we know is durable on the server,
    /// so the snapshot does not include that write. Applying it would silently
    /// revert the user's edit. Returning `false` here causes the reload to be
    /// discarded; the next poll will fetch fresh data.
    ///
    /// `snapshot_seq == None` means the server did not include `X-Latest-Seq`
    /// (older server, or an intermediary stripped it). In that case we fall
    /// back to the conservative `has_pending` check so we never knowingly
    /// overwrite an in-flight write.
    pub(crate) fn reload_is_safe(&self, snapshot_seq: Option<i64>) -> bool {
        match snapshot_seq {
            Some(seq) => seq >= self.latest_acked_seq(),
            None => !self.writer.as_ref().is_some_and(|w| w.has_pending()),
        }
    }

    /// Checks if a background reload has completed and applies the data.
    fn check_reload_complete(&mut self) {
        let Some(ref rx) = self.reload_rx else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.reload_rx = None;
                return;
            }
        };
        self.reload_rx = None;

        match result {
            Ok(ReloadOutcome::NotModified) => {}
            Ok(ReloadOutcome::Modified {
                data,
                etag,
                snapshot_seq,
            }) => {
                if !self.reload_is_safe(snapshot_seq) {
                    // Snapshot predates one of our acked writes — discard.
                    // The next poll cycle will pick up a fresh snapshot that
                    // includes the write. Reset `last_server_poll` so the
                    // retry fires on the next loop iteration instead of
                    // waiting the full SERVER_POLL_SECS.
                    self.last_server_poll = Instant::now()
                        .checked_sub(Duration::from_secs(SERVER_POLL_SECS))
                        .unwrap_or_else(Instant::now);
                    tracing::debug!(
                        snapshot_seq = ?snapshot_seq,
                        acked_seq = self.latest_acked_seq(),
                        "discarding stale background reload",
                    );
                    return;
                }
                self.last_reload_etag = etag;
                self.apply_reload(*data);
            }
            Err(e) => {
                tracing::warn!(error = %e, "Background reload failed");
            }
        }
    }

    /// Applies reload data to local state.
    fn apply_reload(&mut self, data: ReloadData) {
        // Preserve the user's place in the transaction list across the reload.
        // A background reload fires on a timer, so without this the selection,
        // scroll position, and sort would reset out from under the user.
        let selected_id = self.selected_transaction().map(|t| t.id.clone());
        let scroll_offset = self.transactions_view.scroll_offset();

        self.all_transactions = data.transactions;
        let len = self.all_transactions.len();
        self.filtered_indices = (0..len).collect();
        self.transactions_view.update_count(len);
        self.refresh_transaction_sort();
        self.matched_ids_cache = data.matched_ids;
        self.ignored_suggestions_cache = data.ignored_suggestions;

        // Update budgets directly from reload data
        if let Some(ref mut budget) = self.budget_view {
            budget.update_budgets(
                data.budgets,
                &self.all_transactions,
                &self.archived_account_names,
            );
            budget.update_targets(
                data.targets,
                &self.all_transactions,
                &self.archived_account_names,
            );
        }

        // Refresh schedules
        if let Some(ref mut schedule_view) = self.schedule_view {
            schedule_view.refresh(data.schedules);
        }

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

    /// Selects the transaction at the given `all_transactions` index.
    /// Centers the view on the selected transaction.
    pub(crate) fn select_transaction_by_all_idx(&mut self, all_idx: usize) {
        // Find position in filtered_indices
        if let Some(filtered_pos) = self.filtered_indices.iter().position(|&i| i == all_idx) {
            // Find display row for that filtered position
            if let Some(display_row) = self
                .transactions_view
                .find_display_row_for_filtered_pos(filtered_pos)
            {
                self.transactions_view.select(display_row);
                self.transactions_view.center();
            }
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

            self.poll_server_sync();
            self.drain_write_errors();
            self.check_reload_complete();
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
                            && self.settings_view.as_ref().is_some_and(|s| s.editing);
                        if !in_input_field {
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

    /// Polls for Spiir sync completion and periodically refreshes data from server.
    fn poll_server_sync(&mut self) {
        // Check if a background Spiir sync has completed
        if let Some(ref rx) = self.spiir_sync_rx {
            match rx.try_recv() {
                Ok(Ok(imported)) => {
                    self.sync_state.set_success(imported);
                    if let Some(ts) = self.sync_state.last_sync {
                        let _ = self.repo.save_last_sync(ts);
                    }
                    self.spiir_sync_rx = None;
                    // Trigger background reload after Spiir sync
                    self.trigger_background_reload();
                    return;
                }
                Ok(Err(e)) => {
                    self.sync_state.set_error(e.to_string());
                    self.spiir_sync_rx = None;
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.sync_state
                        .set_error("Sync thread disconnected".to_string());
                    self.spiir_sync_rx = None;
                    return;
                }
            }
        }

        // Periodically refresh data from server (non-blocking)
        if self.last_server_poll.elapsed() < Duration::from_secs(SERVER_POLL_SECS) {
            return;
        }
        self.last_server_poll = Instant::now();
        self.trigger_background_reload();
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

    /// Triggers a Spiir bank sync via the server's sync endpoint.
    fn trigger_sync(&mut self) {
        if self.sync_state.is_syncing() {
            return;
        }

        self.sync_state.set_syncing();

        // Build a reqwest client to call the server's Spiir sync endpoint directly
        let server_config = self.repo.load_server_config().ok().flatten();
        let Some((url, api_key)) = server_config else {
            self.sync_state
                .set_error("No server configured".to_string());
            return;
        };

        let (tx, rx) = std::sync::mpsc::channel();

        std::thread::spawn(move || {
            let result = (|| -> color_eyre::Result<usize> {
                let client = reqwest::blocking::Client::new();
                let resp = client
                    .post(format!("{}/api/v1/sync/spiir", url))
                    .bearer_auth(&api_key)
                    .json(&())
                    .send()?;
                if !resp.status().is_success() {
                    color_eyre::eyre::bail!("Spiir sync failed: HTTP {}", resp.status());
                }
                let v: serde_json::Value = resp.json()?;
                Ok(v.get("imported").and_then(|v| v.as_u64()).unwrap_or(0) as usize)
            })();
            let _ = tx.send(result);
        });

        self.spiir_sync_rx = Some(rx);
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
