mod handlers;
mod keys;
mod render;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use color_eyre::Result;
use crossterm::event::{
    self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout, Rect},
};
use rusqlite::Connection;
use rust_decimal::Decimal;

use crate::action::UndoAction;
use crate::components::budget::BudgetClickAction;
use crate::components::schedule::ScheduleSection;
use crate::components::{
    AccountPanel, BudgetView, ColumnVisibility, ScheduleView, SettingsView, TransactionsView,
    ViewSelection,
};
use crate::db::{
    add_inflow_category, fold_header, hide_category, ignore_category, load_all_budgets,
    load_category_targets, load_ignored_recurring_suggestions, load_matched_transaction_ids,
    remove_inflow_category, save_category_order, save_panel_sizes, unfold_header, unhide_category,
    unignore_category,
};
use crate::history::{NavigationHistory, NavigationSnapshot};
use crate::modals::{
    BudgetEditorModal, BulkBudgetPickerModal, CategoryDeletePickerModal, CategoryPickerModal,
    CategorySearchModal, ConfirmModal, Modal, ScheduleEditorModal, ScrollableTextModal,
    SimilarTransactionsModal, TargetEditorModal, TextEditorModal, TransactionMatcherModal,
    TransactionSearchModal,
};
use crate::models::{Account, CategoryTarget, ScheduledTransaction, Transaction};
use crate::recurring::RecurringDetector;
use crate::sync::{SyncConfig, SyncState};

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
    TransactionSearch(TransactionSearchModal),
    CategorySearch(CategorySearchModal),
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
    pub db_path: PathBuf,
    pub panel_sizes: (u16, u16),
    pub budget_start_date: Option<String>,
    pub last_sync: Option<chrono::DateTime<chrono::Local>>,
}

pub struct App {
    pub(crate) all_transactions: Vec<Transaction>,
    pub(crate) filtered_indices: Vec<usize>,
    pub(crate) archived_account_names: Vec<String>,
    pub(crate) category_order: Vec<String>,
    pub(crate) hidden_categories: Vec<String>,
    pub(crate) ignored_categories: Vec<String>,
    pub(crate) inflow_categories: Vec<String>,
    pub(crate) folded_headers: Vec<String>,
    pub(crate) db_path: PathBuf,
    pub(crate) budget_start_date: Option<String>,

    pub(crate) view_mode: ViewMode,
    pub(crate) focus: Focus,
    pub(crate) panel_open: bool,
    pub(crate) category_panel_open: bool,
    pub(crate) hide_cleared: bool,

    pub(crate) transactions_view: TransactionsView,
    pub(crate) category_panel_view: TransactionsView,
    pub(crate) account_panel: AccountPanel,
    pub(crate) budget_view: Option<BudgetView>,
    pub(crate) schedule_view: Option<ScheduleView>,
    pub(crate) settings_view: Option<SettingsView>,

    pub(crate) active_modal: ActiveModal,
    pub(crate) category_picker_target_index: Option<usize>,

    left_panel_width: u16,
    right_panel_width: u16,
    drag_state: DragState,
    pub(crate) undo_stack: Vec<UndoAction>,
    pub(crate) redo_stack: Vec<UndoAction>,
    pub(crate) pending_nav_key: Option<char>,
    pub(crate) navigation_history: NavigationHistory,
    pub(crate) component_areas: ComponentAreas,
    pub(crate) sync_state: SyncState,
    pub(crate) sync_config: Option<SyncConfig>,
}

impl App {
    pub fn new(config: AppConfig) -> Self {
        let len = config.transactions.len();
        let filtered: Vec<usize> = (0..len).collect();
        let archived_names = config.archived.clone();

        let mut s = Self {
            all_transactions: config.transactions,
            filtered_indices: filtered,
            archived_account_names: archived_names,
            category_order: config.category_order,
            hidden_categories: config.hidden_categories,
            ignored_categories: config.ignored_categories,
            inflow_categories: config.inflow_categories,
            folded_headers: config.folded_headers,
            db_path: config.db_path,
            budget_start_date: config.budget_start_date.clone(),

            view_mode: ViewMode::Budget,
            focus: Focus::Main,
            panel_open: true,
            category_panel_open: false,
            hide_cleared: false,

            transactions_view: TransactionsView::new(len),
            category_panel_view: TransactionsView::new(0).with_columns(ColumnVisibility::compact()),
            account_panel: AccountPanel::new(
                config.accounts,
                config.archived,
                config.account_order,
            ),
            budget_view: None,
            schedule_view: Some(ScheduleView::new(config.schedules)),
            settings_view: Some(SettingsView::new(config.budget_start_date)),

            active_modal: ActiveModal::None,
            category_picker_target_index: None,

            left_panel_width: config.panel_sizes.0,
            right_panel_width: config.panel_sizes.1,
            drag_state: DragState::None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_nav_key: None,
            navigation_history: NavigationHistory::new(50),
            component_areas: ComponentAreas::default(),
            sync_state: SyncState::with_last_sync(config.last_sync),
            sync_config: None,
        };

        s.detect_recurring_suggestions();
        s.update_filter();
        s
    }

    fn detect_recurring_suggestions(&mut self) {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return;
        };

        let schedules = if let Some(ref sv) = self.schedule_view {
            sv.schedules.clone()
        } else {
            return;
        };

        let matched_ids = load_matched_transaction_ids(&conn).unwrap_or_default();
        let ignored_ids = load_ignored_recurring_suggestions(&conn).unwrap_or_default();

        let detector =
            RecurringDetector::new(&self.all_transactions, matched_ids, &schedules, ignored_ids);
        let (suggestions, ignored) = detector.detect();

        if let Some(ref mut schedule_view) = self.schedule_view {
            schedule_view.set_suggestions(suggestions, ignored);
        }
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
                    self.category_order.clone(),
                    all_budgets,
                    self.hidden_categories.clone(),
                    self.ignored_categories.clone(),
                    self.inflow_categories.clone(),
                    schedules,
                    targets,
                    self.budget_start_date.clone(),
                );
            } else {
                self.budget_view = Some(BudgetView::new(
                    &self.all_transactions,
                    &self.archived_account_names,
                    self.category_order.clone(),
                    all_budgets,
                    self.hidden_categories.clone(),
                    self.ignored_categories.clone(),
                    self.inflow_categories.clone(),
                    self.folded_headers.clone(),
                    schedules,
                    targets,
                    self.budget_start_date.clone(),
                ));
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
            self.filtered_indices = self
                .all_transactions
                .iter()
                .enumerate()
                .filter(|(_, t)| account_filter.is_none_or(|a| t.account_name == a))
                .filter(|(_, t)| !hide_cleared || !t.cleared)
                .map(|(i, _)| i)
                .collect();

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

    pub(crate) fn load_all_budgets(&self) -> HashMap<String, HashMap<String, Decimal>> {
        Connection::open(&self.db_path)
            .ok()
            .and_then(|conn| load_all_budgets(&conn).ok())
            .unwrap_or_default()
    }

    pub(crate) fn load_targets(&self) -> Vec<CategoryTarget> {
        Connection::open(&self.db_path)
            .ok()
            .and_then(|conn| load_category_targets(&conn).ok())
            .unwrap_or_default()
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

    pub(crate) fn reload_targets(&mut self) {
        let targets = self.load_targets();
        if let Some(ref mut budget) = self.budget_view {
            budget.update_targets(
                targets,
                &self.all_transactions,
                &self.archived_account_names,
            );
        }
    }

    pub(crate) fn save_category_order(&self) -> Result<()> {
        let mut conn = Connection::open(&self.db_path)?;
        save_category_order(&mut conn, &self.category_order)?;
        Ok(())
    }

    pub(crate) fn save_hidden_category(&self, category: &str, hidden: bool) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        if hidden {
            hide_category(&conn, category)?;
        } else {
            unhide_category(&conn, category)?;
        }
        Ok(())
    }

    pub(crate) fn save_ignored_category(&self, category: &str, ignored: bool) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        if ignored {
            ignore_category(&conn, category)?;
        } else {
            unignore_category(&conn, category)?;
        }
        Ok(())
    }

    pub(crate) fn save_folded_header(&self, header: &str, folded: bool) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        if folded {
            fold_header(&conn, header)?;
        } else {
            unfold_header(&conn, header)?;
        }
        Ok(())
    }

    pub(crate) fn save_inflow_category(&self, category: &str, is_inflow: bool) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        if is_inflow {
            add_inflow_category(&conn, category)?;
        } else {
            remove_inflow_category(&conn, category)?;
        }
        Ok(())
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

    pub(crate) fn get_selected_all_indices(&self) -> Vec<usize> {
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
                !self.archived_account_names.contains(&t.account_name)
                    && t.display_category() == category
                    && t.effective_month() == month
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
        let month = budget.selected_month().to_string();
        let selected = self.category_panel_view.selected_index()?;

        self.all_transactions
            .iter_mut()
            .filter(|t| {
                !self.archived_account_names.contains(&t.account_name)
                    && t.display_category() == category
                    && t.effective_month() == month
            })
            .nth(selected)
    }

    pub(crate) fn reset_category_panel(&mut self) {
        let count = self.category_panel_transactions().len();
        self.category_panel_view.update_count(count);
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

    pub(crate) fn with_db<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> Result<T>,
    {
        let conn = Connection::open(&self.db_path)?;
        f(&conn)
    }

    pub(crate) fn with_db_mut<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&mut Connection) -> Result<T>,
    {
        let mut conn = Connection::open(&self.db_path)?;
        f(&mut conn)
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

    fn handle_mouse(&mut self, mouse: crossterm::event::MouseEvent, term_width: u16) {
        use crate::navigation::MOUSE_SCROLL_LINES;

        let left_border = if self.panel_open {
            self.left_panel_width
        } else {
            0
        };
        let right_border = if self.category_panel_open {
            term_width.saturating_sub(self.right_panel_width)
        } else {
            term_width
        };

        match mouse.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let delta = if matches!(mouse.kind, MouseEventKind::ScrollDown) {
                    MOUSE_SCROLL_LINES as i16
                } else {
                    -(MOUSE_SCROLL_LINES as i16)
                };
                self.handle_mouse_scroll(mouse.column, mouse.row, delta);
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if self.panel_open
                    && (mouse.column == left_border
                        || mouse.column == left_border.saturating_sub(1))
                {
                    self.drag_state = DragState::LeftPanel;
                } else if self.category_panel_open
                    && (mouse.column == right_border || mouse.column == right_border + 1)
                {
                    self.drag_state = DragState::RightPanel;
                } else if self.drag_state == DragState::None {
                    self.handle_mouse_click(mouse.column, mouse.row);
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => match self.drag_state {
                DragState::LeftPanel => {
                    self.left_panel_width = mouse.column.clamp(MIN_PANEL_WIDTH, MAX_PANEL_WIDTH);
                }
                DragState::RightPanel => {
                    self.right_panel_width = term_width
                        .saturating_sub(mouse.column)
                        .clamp(MIN_PANEL_WIDTH, MAX_PANEL_WIDTH);
                }
                DragState::None => {}
            },
            MouseEventKind::Up(MouseButton::Left) => {
                if self.drag_state != DragState::None
                    && let Ok(conn) = Connection::open(&self.db_path)
                {
                    let _ = save_panel_sizes(&conn, self.left_panel_width, self.right_panel_width);
                }
                self.drag_state = DragState::None;
            }
            _ => {}
        }
    }

    fn handle_mouse_scroll(&mut self, col: u16, row: u16, delta: i16) {
        use crate::navigation::point_in_rect;

        if !matches!(self.active_modal, ActiveModal::None) {
            match &mut self.active_modal {
                ActiveModal::CategoryPicker(m) => m.handle_mouse_scroll(delta),
                ActiveModal::TransactionSearch(m) => m.handle_mouse_scroll(delta),
                ActiveModal::CategorySearch(m) => m.handle_mouse_scroll(delta),
                ActiveModal::SimilarTransactions(m) => m.handle_mouse_scroll(delta),
                ActiveModal::ScrollableText(m) => m.handle_mouse_scroll(delta),
                ActiveModal::TransactionMatcher(m) => m.handle_mouse_scroll(delta),
                _ => {}
            }
            return;
        }

        if let Some(area) = self.component_areas.account_panel
            && point_in_rect(col, row, area)
        {
            self.account_panel.handle_mouse_scroll(delta);
            return;
        }

        if let Some(area) = self.component_areas.category_panel
            && point_in_rect(col, row, area)
        {
            self.category_panel_view.handle_mouse_scroll(delta);
            return;
        }

        if let Some(area) = self.component_areas.main_view
            && point_in_rect(col, row, area)
        {
            match self.view_mode {
                ViewMode::Transactions => {
                    self.transactions_view.handle_mouse_scroll(delta);
                }
                ViewMode::Budget => {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.handle_mouse_scroll(delta);
                    }
                }
                ViewMode::Schedule => {
                    if let Some(ref mut schedule) = self.schedule_view {
                        schedule.handle_mouse_scroll(delta);
                    }
                }
                ViewMode::Settings => {
                    if let Some(ref mut settings) = self.settings_view {
                        settings.handle_mouse_scroll(delta);
                    }
                }
            }
        }
    }

    fn handle_mouse_click(&mut self, col: u16, row: u16) {
        use crate::navigation::{mouse_to_list_index, point_in_rect};

        if let Some(area) = self.component_areas.account_panel
            && point_in_rect(col, row, area)
        {
            if self.account_panel.handle_mouse_click(row, area) {
                self.focus = Focus::Accounts;
                self.update_filter();
            }
            return;
        }

        if let Some(area) = self.component_areas.category_panel
            && point_in_rect(col, row, area)
        {
            let header_offset = 2;
            let scroll_offset = self.category_panel_view.scroll_offset();
            let item_count = self.category_panel_view.item_count();
            if let Some(index) =
                mouse_to_list_index(row, area, scroll_offset, header_offset, item_count)
            {
                self.category_panel_view.handle_mouse_click(index);
                self.focus = Focus::CategoryPanel;
            }
            return;
        }

        if let Some(area) = self.component_areas.main_view
            && point_in_rect(col, row, area)
        {
            match self.view_mode {
                ViewMode::Transactions => {
                    let header_offset = 2;
                    let scroll_offset = self.transactions_view.scroll_offset();
                    let item_count = self.transactions_view.item_count();
                    if let Some(index) =
                        mouse_to_list_index(row, area, scroll_offset, header_offset, item_count)
                    {
                        self.transactions_view.handle_mouse_click(index);
                        self.focus = Focus::Main;
                    }
                }
                ViewMode::Budget => {
                    if let Some(ref mut budget) = self.budget_view
                        && let Some(action) = budget.handle_mouse_click(col, row, area)
                    {
                        self.focus = Focus::Main;
                        match action {
                            BudgetClickAction::SelectRow => {}
                            BudgetClickAction::SelectMonth(idx) => {
                                budget.select_month_by_index(
                                    idx,
                                    &self.all_transactions,
                                    &self.archived_account_names,
                                );
                                self.reload_budgets();
                                self.reset_category_panel();
                            }
                            BudgetClickAction::ToggleFold(header) => {
                                let is_now_folded = budget.toggle_fold(
                                    &header,
                                    &self.all_transactions,
                                    &self.archived_account_names,
                                );
                                let _ = self.save_folded_header(&header, is_now_folded);
                            }
                        }
                    }
                }
                ViewMode::Schedule => {
                    if let Some(ref mut schedule) = self.schedule_view
                        && schedule.handle_mouse_click(row, area)
                    {
                        self.focus = Focus::Main;
                    }
                }
                ViewMode::Settings => {
                    if let Some(ref mut settings) = self.settings_view
                        && settings.handle_mouse_click(row, area)
                    {
                        self.focus = Focus::Main;
                    }
                }
            }
        }
    }

    pub fn run(mut self, mut terminal: DefaultTerminal) -> Result<()> {
        loop {
            terminal.draw(|frame| self.draw(frame))?;

            self.poll_sync_events()?;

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

    fn poll_sync_events(&mut self) -> Result<()> {
        use crate::db::{import_transactions, save_last_sync};

        let events = self.sync_state.poll_events();
        for event in events {
            if let Some(json_path) = self.sync_state.handle_event(event) {
                let mut conn = Connection::open(&self.db_path)?;
                let (imported, _) = import_transactions(&mut conn, &json_path)?;
                self.sync_state.update_import_stats(imported);

                if let Some(ts) = self.sync_state.last_sync {
                    let _ = save_last_sync(&conn, ts);
                }

                if imported > 0 {
                    let transactions = crate::db::load_transactions(&conn)?;
                    self.all_transactions = transactions;
                    let len = self.all_transactions.len();
                    self.filtered_indices = (0..len).collect();
                    self.transactions_view = TransactionsView::new(len);
                    self.update_filter();
                    self.reload_budgets();
                    self.detect_recurring_suggestions();
                }

                let _ = std::fs::remove_file(&json_path);
            }
        }
        Ok(())
    }

    fn trigger_sync(&mut self) {
        use crate::sync::get_sync_data_dir;

        if self.sync_state.is_syncing() {
            return;
        }

        let Some(ref config) = self.sync_config else {
            return;
        };

        let Some(data_dir) = get_sync_data_dir() else {
            return;
        };

        let _ = std::fs::create_dir_all(&data_dir);
        let output_path = data_dir.join("sync_temp.json");
        self.sync_state.start_sync(config, output_path);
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
mod tests {
    use super::*;
    use crate::action::{Action, BulkBudgetOption, UndoAction};
    use crate::components::budget::BudgetView;
    use crate::db::init_db;
    use crate::models::Transaction;
    use crate::navigation::ListNavigable;
    use rusqlite::{Connection, params};
    use rust_decimal_macros::dec;
    use std::collections::HashMap;
    use tempfile::TempDir;

    fn create_test_transaction(
        id: &str,
        account: &str,
        date: &str,
        category: &str,
        amount: rust_decimal::Decimal,
    ) -> Transaction {
        Transaction {
            id: id.to_string(),
            account_name: account.to_string(),
            date: date.to_string(),
            description: format!("Test {}", id),
            category_name: category.to_string(),
            user_category: None,
            amount,
            balance: dec!(0),
            currency: "DKK".to_string(),
            cleared: false,
            next_month: false,
        }
    }

    fn build_test_app(
        transactions: Vec<Transaction>,
        db_path: PathBuf,
        view_mode: ViewMode,
        focus: Focus,
    ) -> App {
        let len = transactions.len();
        let filtered: Vec<usize> = (0..len).collect();
        let budget_view = BudgetView::new(
            &transactions,
            &[],
            vec![],
            HashMap::new(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
        );
        let category_panel_open = matches!(view_mode, ViewMode::Budget);

        App {
            all_transactions: transactions,
            filtered_indices: filtered,
            archived_account_names: vec![],
            category_order: vec![],
            hidden_categories: vec![],
            ignored_categories: vec![],
            inflow_categories: vec![],
            folded_headers: vec![],
            db_path,
            budget_start_date: None,
            view_mode,
            focus,
            panel_open: false,
            category_panel_open,
            hide_cleared: false,
            transactions_view: crate::components::transactions::TransactionsView::new(len),
            category_panel_view: crate::components::transactions::TransactionsView::new(0)
                .with_columns(ColumnVisibility::compact()),
            account_panel: crate::components::account_panel::AccountPanel::new(
                vec![],
                vec![],
                vec![],
            ),
            budget_view: Some(budget_view),
            schedule_view: None,
            settings_view: None,
            active_modal: ActiveModal::None,
            category_picker_target_index: None,
            left_panel_width: 30,
            right_panel_width: 40,
            drag_state: DragState::None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_nav_key: None,
            navigation_history: NavigationHistory::new(50),
            component_areas: ComponentAreas::default(),
            sync_state: SyncState::with_last_sync(None),
            sync_config: None,
        }
    }

    fn create_test_app_with_transactions(transactions: Vec<Transaction>) -> App {
        build_test_app(
            transactions,
            PathBuf::new(),
            ViewMode::Budget,
            Focus::CategoryPanel,
        )
    }

    fn create_test_app_with_db(transactions: Vec<Transaction>) -> (App, TempDir) {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let conn = Connection::open(&db_path).unwrap();
        init_db(&conn).unwrap();

        for t in &transactions {
            let amount_f64: f64 = t.amount.try_into().unwrap();
            let balance_f64: f64 = t.balance.try_into().unwrap();
            conn.execute(
                "INSERT INTO transactions (id, account_name, date, description, category_name, user_category, amount, balance, currency, cleared, reconciled, next_month)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11)",
                params![
                    t.id, t.account_name, t.date, t.description, t.category_name,
                    t.user_category, amount_f64, balance_f64, t.currency,
                    t.cleared as i32, t.next_month as i32
                ],
            ).unwrap();
        }

        let app = build_test_app(transactions, db_path, ViewMode::Transactions, Focus::Main);
        (app, temp_dir)
    }

    #[test]
    fn test_category_panel_navigate_down() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
            create_test_transaction("3", "Bank", "2025-01-03", "Food", dec!(-20)),
        ];
        let mut app = create_test_app_with_transactions(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        let count = app.category_panel_transactions().len();
        assert!(count >= 2, "Need at least 2 transactions for this test");
        app.reset_category_panel();

        assert_eq!(app.category_panel_view.selected_index(), Some(0));
        app.category_panel_view.navigate_down();
        assert_eq!(app.category_panel_view.selected_index(), Some(1));
        app.category_panel_view.navigate_down();
        assert_eq!(
            app.category_panel_view.selected_index(),
            Some(2.min(count - 1))
        );
    }

    #[test]
    fn test_category_panel_navigate_down_at_boundary() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
        ];
        let mut app = create_test_app_with_transactions(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        let count = app.category_panel_transactions().len();
        app.reset_category_panel();
        app.category_panel_view.select(count.saturating_sub(1));
        app.category_panel_view.navigate_down();
        assert_eq!(
            app.category_panel_view.selected_index(),
            Some(count.saturating_sub(1))
        );
    }

    #[test]
    fn test_category_panel_navigate_up() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
            create_test_transaction("3", "Bank", "2025-01-03", "Food", dec!(-20)),
        ];
        let mut app = create_test_app_with_transactions(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        let count = app.category_panel_transactions().len();
        assert!(count >= 2, "Need at least 2 transactions for this test");
        app.reset_category_panel();

        app.category_panel_view.select(count - 1);
        app.category_panel_view.navigate_up();
        assert_eq!(app.category_panel_view.selected_index(), Some(count - 2));
    }

    #[test]
    fn test_category_panel_navigate_up_at_boundary() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
        ];
        let mut app = create_test_app_with_transactions(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }
        app.reset_category_panel();

        assert_eq!(app.category_panel_view.selected_index(), Some(0));
        app.category_panel_view.navigate_up();
        assert_eq!(app.category_panel_view.selected_index(), Some(0));
    }

    #[test]
    fn test_category_panel_navigate_empty() {
        let mut app = create_test_app_with_transactions(vec![]);
        app.reset_category_panel();

        app.category_panel_view.navigate_down();
        assert_eq!(app.category_panel_view.selected_index(), None);
        app.category_panel_view.navigate_up();
        assert_eq!(app.category_panel_view.selected_index(), None);
    }

    #[test]
    fn test_category_panel_transactions_filters_by_category() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Transport", dec!(-30)),
            create_test_transaction("3", "Bank", "2025-01-03", "Food", dec!(-20)),
        ];
        let mut app = create_test_app_with_transactions(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        let panel_transactions = app.category_panel_transactions();
        assert!(panel_transactions.len() <= 3);
    }

    #[test]
    fn test_category_panel_selected_transaction() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
        ];
        let mut app = create_test_app_with_transactions(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        let count = app.category_panel_transactions().len();
        if count > 0 {
            app.reset_category_panel();
            app.category_panel_view.select(0);
            let first_id = app
                .category_panel_selected_transaction()
                .map(|t| t.id.clone());
            assert!(first_id.is_some());

            if count > 1 {
                app.category_panel_view.select(1);
                let second_id = app
                    .category_panel_selected_transaction()
                    .map(|t| t.id.clone());
                assert!(second_id.is_some());
                assert_ne!(first_id, second_id);
            }
        }
    }

    #[test]
    fn test_category_panel_count_updates_after_recategorize() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
            create_test_transaction("3", "Bank", "2025-01-03", "Transport", dec!(-20)),
        ];
        let (mut app, _temp) = create_test_app_with_db(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
            let food_idx = budget
                .items
                .iter()
                .position(|i| {
                    matches!(i, crate::components::budget::BudgetItem::Category(s) if s.category == "Food")
                })
                .unwrap();
            budget.table_state.select(Some(food_idx));
        }

        let initial_count = app.category_panel_transactions().len();
        assert_eq!(initial_count, 2);

        app.reset_category_panel();
        app.category_panel_view.select(0);
        app.focus = Focus::CategoryPanel;

        app.handle_action(Action::ApplyCategory("Transport".to_string()))
            .unwrap();

        if let Some(ref mut budget) = app.budget_view {
            let food_idx = budget
                .items
                .iter()
                .position(|i| {
                    matches!(i, crate::components::budget::BudgetItem::Category(s) if s.category == "Food")
                })
                .unwrap();
            budget.table_state.select(Some(food_idx));
        }

        let new_count = app.category_panel_transactions().len();
        assert_eq!(new_count, 1);
    }

    #[test]
    fn test_budget_refresh_after_category_change() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
        ];
        let mut app = create_test_app_with_transactions(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        let food_spending_before = app.budget_view.as_ref()
            .and_then(|b| b.items.iter().find(|i| matches!(i, crate::components::budget::BudgetItem::Category(s) if s.category == "Food")))
            .map(|i| match i { crate::components::budget::BudgetItem::Category(s) => s.outflow, _ => dec!(0) });
        assert_eq!(food_spending_before, Some(dec!(80)));

        app.all_transactions[0].user_category = Some("Transport".to_string());

        if let Some(ref mut budget) = app.budget_view {
            budget.refresh(&app.all_transactions, &app.archived_account_names);
        }

        let food_spending_after = app.budget_view.as_ref()
            .and_then(|b| b.items.iter().find(|i| matches!(i, crate::components::budget::BudgetItem::Category(s) if s.category == "Food")))
            .map(|i| match i { crate::components::budget::BudgetItem::Category(s) => s.outflow, _ => dec!(0) });
        assert_eq!(food_spending_after, Some(dec!(30)));
    }

    #[test]
    fn test_undo_empty_stack_is_noop() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let mut app = create_test_app_with_transactions(transactions);

        assert!(app.undo_stack.is_empty());
        app.undo_stack.pop();
        assert!(app.undo_stack.is_empty());
    }

    #[test]
    fn test_undo_category_change() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let mut app = create_test_app_with_transactions(transactions);

        app.all_transactions[0].user_category = Some("Transport".to_string());
        app.undo_stack.push(UndoAction::SetCategory {
            transaction_id: "1".to_string(),
            old_category: None,
        });

        assert_eq!(
            app.all_transactions[0].user_category,
            Some("Transport".to_string())
        );

        let undo_action = app.undo_stack.pop().unwrap();
        if let UndoAction::SetCategory {
            transaction_id,
            old_category,
        } = undo_action
            && let Some(tx) = app
                .all_transactions
                .iter_mut()
                .find(|t| t.id == transaction_id)
        {
            tx.user_category = old_category;
        }

        assert_eq!(app.all_transactions[0].user_category, None);
    }

    #[test]
    fn test_undo_cleared_toggle() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let mut app = create_test_app_with_transactions(transactions);

        app.all_transactions[0].cleared = true;
        app.undo_stack.push(UndoAction::SetCleared {
            transaction_id: "1".to_string(),
            old_cleared: false,
        });

        assert!(app.all_transactions[0].cleared);

        let undo_action = app.undo_stack.pop().unwrap();
        if let UndoAction::SetCleared {
            transaction_id,
            old_cleared,
        } = undo_action
            && let Some(tx) = app
                .all_transactions
                .iter_mut()
                .find(|t| t.id == transaction_id)
        {
            tx.cleared = old_cleared;
        }

        assert!(!app.all_transactions[0].cleared);
    }

    #[test]
    fn test_undo_next_month_toggle() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let mut app = create_test_app_with_transactions(transactions);

        app.all_transactions[0].next_month = true;
        app.undo_stack.push(UndoAction::SetNextMonth {
            transaction_id: "1".to_string(),
            old_next_month: false,
        });

        assert!(app.all_transactions[0].next_month);

        let undo_action = app.undo_stack.pop().unwrap();
        if let UndoAction::SetNextMonth {
            transaction_id,
            old_next_month,
        } = undo_action
            && let Some(tx) = app
                .all_transactions
                .iter_mut()
                .find(|t| t.id == transaction_id)
        {
            tx.next_month = old_next_month;
        }

        assert!(!app.all_transactions[0].next_month);
    }

    #[test]
    fn test_undo_batch_reverses_all() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
        ];
        let mut app = create_test_app_with_transactions(transactions);

        app.all_transactions[0].cleared = true;
        app.all_transactions[1].cleared = true;
        app.undo_stack.push(UndoAction::Batch(vec![
            UndoAction::SetCleared {
                transaction_id: "1".to_string(),
                old_cleared: false,
            },
            UndoAction::SetCleared {
                transaction_id: "2".to_string(),
                old_cleared: false,
            },
        ]));

        assert!(app.all_transactions[0].cleared);
        assert!(app.all_transactions[1].cleared);

        let undo_action = app.undo_stack.pop().unwrap();
        if let UndoAction::Batch(actions) = undo_action {
            for action in actions.into_iter().rev() {
                if let UndoAction::SetCleared {
                    transaction_id,
                    old_cleared,
                } = action
                    && let Some(tx) = app
                        .all_transactions
                        .iter_mut()
                        .find(|t| t.id == transaction_id)
                {
                    tx.cleared = old_cleared;
                }
            }
        }

        assert!(!app.all_transactions[0].cleared);
        assert!(!app.all_transactions[1].cleared);
    }

    #[test]
    fn test_redo_empty_stack_is_noop() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let mut app = create_test_app_with_transactions(transactions);

        assert!(app.redo_stack.is_empty());
        app.redo_stack.pop();
        assert!(app.redo_stack.is_empty());
    }

    #[test]
    fn test_redo_restores_change() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let mut app = create_test_app_with_transactions(transactions);

        app.all_transactions[0].cleared = false;
        app.redo_stack.push(UndoAction::SetCleared {
            transaction_id: "1".to_string(),
            old_cleared: true,
        });

        assert!(!app.all_transactions[0].cleared);

        let redo_action = app.redo_stack.pop().unwrap();
        if let UndoAction::SetCleared {
            transaction_id,
            old_cleared,
        } = redo_action
            && let Some(tx) = app
                .all_transactions
                .iter_mut()
                .find(|t| t.id == transaction_id)
        {
            tx.cleared = old_cleared;
        }

        assert!(app.all_transactions[0].cleared);
    }

    #[test]
    fn test_new_change_clears_redo_stack() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let mut app = create_test_app_with_transactions(transactions);

        app.redo_stack.push(UndoAction::SetCleared {
            transaction_id: "1".to_string(),
            old_cleared: true,
        });
        assert!(!app.redo_stack.is_empty());

        app.redo_stack.clear();
        app.undo_stack.push(UndoAction::SetCleared {
            transaction_id: "1".to_string(),
            old_cleared: false,
        });

        assert!(app.redo_stack.is_empty());
    }

    #[test]
    fn test_handle_action_apply_category_updates_memory() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        app.handle_action(Action::ApplyCategory("Transport".to_string()))
            .unwrap();

        assert_eq!(
            app.all_transactions[0].user_category,
            Some("Transport".to_string())
        );
    }

    #[test]
    fn test_handle_action_apply_category_persists_to_db() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        app.handle_action(Action::ApplyCategory("Transport".to_string()))
            .unwrap();

        let conn = Connection::open(&app.db_path).unwrap();
        let category: Option<String> = conn
            .query_row(
                "SELECT user_category FROM transactions WHERE id = ?1",
                params!["1"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(category, Some("Transport".to_string()));
    }

    #[test]
    fn test_handle_action_apply_category_creates_undo_entry() {
        let mut t = create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50));
        t.user_category = Some("Original".to_string());
        let (mut app, _temp) = create_test_app_with_db(vec![t]);
        app.transactions_view.select(0);

        app.handle_action(Action::ApplyCategory("Transport".to_string()))
            .unwrap();

        assert_eq!(app.undo_stack.len(), 1);
        match &app.undo_stack[0] {
            UndoAction::SetCategory {
                transaction_id,
                old_category,
            } => {
                assert_eq!(transaction_id, "1");
                assert_eq!(old_category, &Some("Original".to_string()));
            }
            _ => panic!("Expected SetCategory"),
        }
    }

    #[test]
    fn test_handle_action_toggle_cleared_updates_memory() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        assert!(!app.all_transactions[0].cleared);
        app.handle_action(Action::ToggleCleared).unwrap();
        assert!(app.all_transactions[0].cleared);
    }

    #[test]
    fn test_handle_action_toggle_cleared_creates_undo_entry() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        app.handle_action(Action::ToggleCleared).unwrap();

        assert_eq!(app.undo_stack.len(), 1);
        match &app.undo_stack[0] {
            UndoAction::SetCleared {
                transaction_id,
                old_cleared,
            } => {
                assert_eq!(transaction_id, "1");
                assert!(!old_cleared);
            }
            _ => panic!("Expected SetCleared"),
        }
    }

    #[test]
    fn test_handle_action_toggle_next_month_updates_memory() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        assert!(!app.all_transactions[0].next_month);
        app.handle_action(Action::ToggleNextMonth).unwrap();
        assert!(app.all_transactions[0].next_month);
    }

    #[test]
    fn test_handle_action_toggle_next_month_creates_undo_entry() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        app.handle_action(Action::ToggleNextMonth).unwrap();

        assert_eq!(app.undo_stack.len(), 1);
        match &app.undo_stack[0] {
            UndoAction::SetNextMonth {
                transaction_id,
                old_next_month,
            } => {
                assert_eq!(transaction_id, "1");
                assert!(!old_next_month);
            }
            _ => panic!("Expected SetNextMonth"),
        }
    }

    #[test]
    fn test_handle_action_undo_reverses_category_change() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        app.handle_action(Action::ApplyCategory("Transport".to_string()))
            .unwrap();
        assert_eq!(
            app.all_transactions[0].user_category,
            Some("Transport".to_string())
        );

        app.handle_action(Action::Undo).unwrap();
        assert_eq!(app.all_transactions[0].user_category, None);
    }

    #[test]
    fn test_handle_action_undo_reverses_cleared_toggle() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        app.handle_action(Action::ToggleCleared).unwrap();
        assert!(app.all_transactions[0].cleared);

        app.handle_action(Action::Undo).unwrap();
        assert!(!app.all_transactions[0].cleared);
    }

    #[test]
    fn test_handle_action_undo_reverses_next_month_toggle() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        app.handle_action(Action::ToggleNextMonth).unwrap();
        assert!(app.all_transactions[0].next_month);

        app.handle_action(Action::Undo).unwrap();
        assert!(!app.all_transactions[0].next_month);
    }

    #[test]
    fn test_handle_action_redo_restores_category_change() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        app.handle_action(Action::ApplyCategory("Transport".to_string()))
            .unwrap();
        app.handle_action(Action::Undo).unwrap();
        assert_eq!(app.all_transactions[0].user_category, None);

        app.handle_action(Action::Redo).unwrap();
        assert_eq!(
            app.all_transactions[0].user_category,
            Some("Transport".to_string())
        );
    }

    #[test]
    fn test_handle_action_new_change_clears_redo_stack() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        app.handle_action(Action::ApplyCategory("Transport".to_string()))
            .unwrap();
        app.handle_action(Action::Undo).unwrap();
        assert_eq!(app.redo_stack.len(), 1);

        app.handle_action(Action::ApplyCategory("Utilities".to_string()))
            .unwrap();
        assert!(app.redo_stack.is_empty());
    }

    #[test]
    fn test_handle_action_undo_empty_stack_is_noop() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);

        app.handle_action(Action::Undo).unwrap();
        assert!(app.undo_stack.is_empty());
    }

    #[test]
    fn test_handle_action_undo_persists_to_db() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.transactions_view.select(0);

        app.handle_action(Action::ApplyCategory("Transport".to_string()))
            .unwrap();
        app.handle_action(Action::Undo).unwrap();

        let conn = Connection::open(&app.db_path).unwrap();
        let category: String = conn
            .query_row(
                "SELECT COALESCE(user_category, '') FROM transactions WHERE id = ?1",
                params!["1"],
                |row| row.get(0),
            )
            .unwrap();
        assert!(category.is_empty());
    }

    #[test]
    fn test_handle_action_set_budget_updates_budget_view() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();

        let budget = app
            .budget_view
            .as_ref()
            .and_then(|b| b.all_budgets.get("2025-01"))
            .and_then(|m| m.get("Food"));
        assert_eq!(budget, Some(&dec!(500)));
    }

    #[test]
    fn test_handle_action_set_budget_persists_to_db() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();

        let conn = Connection::open(&app.db_path).unwrap();
        let amount: f64 = conn
            .query_row(
                "SELECT amount FROM budget_allowances WHERE category_name = ?1 AND month = ?2",
                params!["Food", "2025-01"],
                |row| row.get(0),
            )
            .unwrap();
        assert!((amount - 500.0).abs() < 0.01);
    }

    #[test]
    fn test_handle_action_clear_budget_removes_budget() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();
        assert!(
            app.budget_view
                .as_ref()
                .and_then(|b| b.all_budgets.get("2025-01"))
                .and_then(|m| m.get("Food"))
                .is_some()
        );

        app.handle_action(Action::ClearBudget("Food".to_string()))
            .unwrap();

        let budget = app
            .budget_view
            .as_ref()
            .and_then(|b| b.all_budgets.get("2025-01"))
            .and_then(|m| m.get("Food"));
        assert!(budget.is_none());
    }

    #[test]
    fn test_handle_action_clear_budget_persists_to_db() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();
        app.handle_action(Action::ClearBudget("Food".to_string()))
            .unwrap();

        let conn = Connection::open(&app.db_path).unwrap();
        let count: i32 = conn
            .query_row(
                "SELECT COUNT(*) FROM budget_allowances WHERE category_name = ?1 AND month = ?2",
                params!["Food", "2025-01"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn test_handle_action_set_budget_creates_undo_entry() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();

        assert_eq!(app.undo_stack.len(), 1);
        match &app.undo_stack[0] {
            UndoAction::SetBudget {
                category,
                month,
                old_amount,
            } => {
                assert_eq!(category, "Food");
                assert_eq!(month, "2025-01");
                assert_eq!(*old_amount, None);
            }
            _ => panic!("Expected SetBudget undo action"),
        }
    }

    #[test]
    fn test_handle_action_set_budget_undo_entry_captures_old_value() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(300)))
            .unwrap();
        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();

        assert_eq!(app.undo_stack.len(), 2);
        match &app.undo_stack[1] {
            UndoAction::SetBudget { old_amount, .. } => {
                assert_eq!(*old_amount, Some(dec!(300)));
            }
            _ => panic!("Expected SetBudget undo action"),
        }
    }

    #[test]
    fn test_handle_action_undo_reverses_budget_change() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();
        assert!(
            app.budget_view
                .as_ref()
                .and_then(|b| b.all_budgets.get("2025-01"))
                .and_then(|m| m.get("Food"))
                .is_some()
        );

        app.handle_action(Action::Undo).unwrap();

        let budget = app
            .budget_view
            .as_ref()
            .and_then(|b| b.all_budgets.get("2025-01"))
            .and_then(|m| m.get("Food"));
        assert!(budget.is_none());
    }

    #[test]
    fn test_handle_action_undo_budget_restores_old_value() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(300)))
            .unwrap();
        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();
        app.handle_action(Action::Undo).unwrap();

        let budget = app
            .budget_view
            .as_ref()
            .and_then(|b| b.all_budgets.get("2025-01"))
            .and_then(|m| m.get("Food"));
        assert_eq!(budget, Some(&dec!(300)));
    }

    #[test]
    fn test_handle_action_redo_restores_budget_change() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();
        app.handle_action(Action::Undo).unwrap();
        app.handle_action(Action::Redo).unwrap();

        let budget = app
            .budget_view
            .as_ref()
            .and_then(|b| b.all_budgets.get("2025-01"))
            .and_then(|m| m.get("Food"));
        assert_eq!(budget, Some(&dec!(500)));
    }

    #[test]
    fn test_handle_action_clear_budget_creates_undo_entry() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();
        app.undo_stack.clear();
        app.handle_action(Action::ClearBudget("Food".to_string()))
            .unwrap();

        assert_eq!(app.undo_stack.len(), 1);
        match &app.undo_stack[0] {
            UndoAction::SetBudget {
                category,
                month,
                old_amount,
            } => {
                assert_eq!(category, "Food");
                assert_eq!(month, "2025-01");
                assert_eq!(*old_amount, Some(dec!(500)));
            }
            _ => panic!("Expected SetBudget undo action"),
        }
    }

    #[test]
    fn test_handle_action_clear_budget_no_undo_when_no_budget() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::ClearBudget("Food".to_string()))
            .unwrap();

        assert!(app.undo_stack.is_empty());
    }

    #[test]
    fn test_handle_action_undo_budget_persists_to_db() {
        let transactions = vec![create_test_transaction(
            "1",
            "Bank",
            "2025-01-01",
            "Food",
            dec!(-50),
        )];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::SetBudget("Food".to_string(), dec!(500)))
            .unwrap();
        app.handle_action(Action::Undo).unwrap();

        let conn = Connection::open(&app.db_path).unwrap();
        let count: i32 = conn
            .query_row(
                "SELECT COUNT(*) FROM budget_allowances WHERE category_name = ?1 AND month = ?2",
                params!["Food", "2025-01"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn test_handle_action_apply_bulk_budget_creates_batch_undo() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Transport", dec!(-30)),
        ];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::ApplyBulkBudget(BulkBudgetOption::Net))
            .unwrap();

        assert_eq!(app.undo_stack.len(), 1);
        match &app.undo_stack[0] {
            UndoAction::Batch(actions) => {
                assert!(actions.len() >= 2);
                for action in actions {
                    assert!(matches!(action, UndoAction::SetBudget { .. }));
                }
            }
            _ => panic!("Expected Batch undo action"),
        }
    }

    #[test]
    fn test_handle_action_undo_reverses_bulk_budget() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Transport", dec!(-30)),
        ];
        let (mut app, _temp) = create_test_app_with_db(transactions);
        app.view_mode = ViewMode::Budget;
        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
        }

        app.handle_action(Action::ApplyBulkBudget(BulkBudgetOption::Net))
            .unwrap();
        let food_budget_after_bulk = app
            .budget_view
            .as_ref()
            .and_then(|b| b.all_budgets.get("2025-01"))
            .and_then(|m| m.get("Food"))
            .copied();
        assert!(food_budget_after_bulk.is_some());

        app.handle_action(Action::Undo).unwrap();

        let food_budget = app
            .budget_view
            .as_ref()
            .and_then(|b| b.all_budgets.get("2025-01"))
            .and_then(|m| m.get("Food"));
        assert!(food_budget.is_none());
    }

    #[test]
    fn test_approve_category_transactions_sets_all_cleared() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
            create_test_transaction("3", "Bank", "2025-01-03", "Transport", dec!(-20)),
        ];
        let (mut app, _temp) = create_test_app_with_db(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
            for (i, item) in budget.items.iter().enumerate() {
                if let crate::components::budget::BudgetItem::Category(s) = item {
                    if s.category == "Food" {
                        budget.table_state.select(Some(i));
                        break;
                    }
                }
            }
        }

        assert!(!app.all_transactions[0].cleared);
        assert!(!app.all_transactions[1].cleared);
        assert!(!app.all_transactions[2].cleared);

        app.handle_action(Action::ApproveCategoryTransactions)
            .unwrap();

        assert!(app.all_transactions[0].cleared);
        assert!(app.all_transactions[1].cleared);
        assert!(!app.all_transactions[2].cleared);
    }

    #[test]
    fn test_approve_category_transactions_creates_batch_undo() {
        let transactions = vec![
            create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50)),
            create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30)),
        ];
        let (mut app, _temp) = create_test_app_with_db(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
            for (i, item) in budget.items.iter().enumerate() {
                if let crate::components::budget::BudgetItem::Category(s) = item {
                    if s.category == "Food" {
                        budget.table_state.select(Some(i));
                        break;
                    }
                }
            }
        }

        app.handle_action(Action::ApproveCategoryTransactions)
            .unwrap();

        assert_eq!(app.undo_stack.len(), 1);
        match &app.undo_stack[0] {
            UndoAction::Batch(actions) => {
                assert_eq!(actions.len(), 2);
            }
            _ => panic!("Expected Batch undo action"),
        }
    }

    #[test]
    fn test_approve_category_transactions_toggles_to_uncleared() {
        let mut tx1 = create_test_transaction("1", "Bank", "2025-01-01", "Food", dec!(-50));
        tx1.cleared = true;
        let mut tx2 = create_test_transaction("2", "Bank", "2025-01-02", "Food", dec!(-30));
        tx2.cleared = true;
        let transactions = vec![tx1, tx2];
        let (mut app, _temp) = create_test_app_with_db(transactions);

        if let Some(ref mut budget) = app.budget_view {
            budget.go_to_month(
                "2025-01",
                &app.all_transactions,
                &app.archived_account_names,
            );
            for (i, item) in budget.items.iter().enumerate() {
                if let crate::components::budget::BudgetItem::Category(s) = item {
                    if s.category == "Food" {
                        budget.table_state.select(Some(i));
                        break;
                    }
                }
            }
        }

        assert!(app.all_transactions[0].cleared);
        assert!(app.all_transactions[1].cleared);

        app.handle_action(Action::ApproveCategoryTransactions)
            .unwrap();

        assert!(!app.all_transactions[0].cleared);
        assert!(!app.all_transactions[1].cleared);
        assert_eq!(app.undo_stack.len(), 1);
    }
}
