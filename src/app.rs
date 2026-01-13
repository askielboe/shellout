use std::collections::HashMap;
use std::path::PathBuf;

use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{layout::{Constraint, Layout}, style::Stylize, DefaultTerminal, Frame};
use rust_decimal::Decimal;
use rusqlite::Connection;

use crate::action::Action;
use crate::components::{AccountPanel, BudgetView, Component, Footer, ScheduleView, TransactionsView};
use crate::db::{
    archive_account, delete_scheduled_transaction, get_candidate_transactions,
    get_cleared_balance, get_reconciled_balance, hide_category, load_budget_allowances,
    load_categories, load_scheduled_transactions, reconcile_account, save_account_order,
    save_budget_allowance, save_category_order, save_schedule_match,
    save_scheduled_transaction, set_transaction_cleared, unarchive_account, unhide_category,
    update_schedule_next_date, update_user_category,
};
use crate::models::{Account, ScheduledTransaction, Transaction};
use crate::modals::{
    AllowanceEditorModal, CategoryPickerModal, HeaderEditorModal, Modal, ModalResult,
    ReconciliationModal, ScheduleEditorModal, TransactionMatcherModal,
};
use crate::picker::AccountPicker;
use crate::utils::truncate;

const DEFAULT_PANEL_WIDTH: u16 = 30;
const DEFAULT_CATEGORY_PANEL_WIDTH: u16 = 40;
const MIN_PANEL_WIDTH: u16 = 20;
const MAX_PANEL_WIDTH: u16 = 60;

#[derive(Clone, Copy, PartialEq)]
pub enum ViewMode {
    Transactions,
    Budget,
    Schedule,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Focus {
    Accounts,
    Main,
}

enum ActiveModal {
    None,
    CategoryPicker(CategoryPickerModal),
    AccountPicker(AccountPicker),
    HeaderEditor(HeaderEditorModal),
    AllowanceEditor(AllowanceEditorModal),
    ScheduleEditor(ScheduleEditorModal),
    TransactionMatcher(TransactionMatcherModal),
    Reconciliation(ReconciliationModal),
}

enum DragState {
    None,
    LeftPanel,
    RightPanel,
}

pub struct App {
    all_transactions: Vec<Transaction>,
    filtered_indices: Vec<usize>,
    archived_account_names: Vec<String>,
    category_order: Vec<String>,
    hidden_categories: Vec<String>,
    db_path: PathBuf,

    view_mode: ViewMode,
    focus: Focus,
    panel_open: bool,
    category_panel_open: bool,
    category_panel_scroll: usize,

    transactions_view: TransactionsView,
    account_panel: AccountPanel,
    budget_view: Option<BudgetView>,
    schedule_view: Option<ScheduleView>,

    active_modal: ActiveModal,

    left_panel_width: u16,
    right_panel_width: u16,
    drag_state: DragState,
}

impl App {
    pub fn new(
        transactions: Vec<Transaction>,
        accounts: Vec<Account>,
        archived: Vec<String>,
        account_order: Vec<String>,
        category_order: Vec<String>,
        hidden_categories: Vec<String>,
        schedules: Vec<ScheduledTransaction>,
        db_path: PathBuf,
    ) -> Self {
        let len = transactions.len();
        let filtered: Vec<usize> = (0..len).collect();
        let archived_names = archived.clone();

        Self {
            all_transactions: transactions,
            filtered_indices: filtered,
            archived_account_names: archived_names,
            category_order,
            hidden_categories,
            db_path,

            view_mode: ViewMode::Transactions,
            focus: Focus::Main,
            panel_open: false,
            category_panel_open: false,
            category_panel_scroll: 0,

            transactions_view: TransactionsView::new(len),
            account_panel: AccountPanel::new(accounts, archived, account_order),
            budget_view: None,
            schedule_view: Some(ScheduleView::new(schedules)),

            active_modal: ActiveModal::None,

            left_panel_width: DEFAULT_PANEL_WIDTH,
            right_panel_width: DEFAULT_CATEGORY_PANEL_WIDTH,
            drag_state: DragState::None,
        }
    }

    fn update_filter(&mut self) {
        if self.account_panel.is_budget_selected() {
            self.view_mode = ViewMode::Budget;
            let months: Vec<String> = self.all_transactions
                .iter()
                .filter(|t| !self.archived_account_names.contains(&t.account_name))
                .map(|t| t.date.get(0..7).unwrap_or("").to_string())
                .collect();
            let mut sorted_months = months;
            sorted_months.sort();
            sorted_months.dedup();
            sorted_months.reverse();
            let selected_month = sorted_months.first().map(|s| s.as_str()).unwrap_or("");
            let allowances = self.load_allowances_for_month(selected_month);
            self.budget_view = Some(BudgetView::new(
                &self.all_transactions,
                &self.archived_account_names,
                self.category_order.clone(),
                allowances,
                self.hidden_categories.clone(),
            ));
        } else if self.account_panel.is_schedule_selected() {
            self.view_mode = ViewMode::Schedule;
            self.budget_view = None;
        } else {
            self.view_mode = ViewMode::Transactions;
            self.budget_view = None;

            let account_filter = self.account_panel.selected_account();
            self.filtered_indices = self.all_transactions
                .iter()
                .enumerate()
                .filter(|(_, t)| account_filter.map_or(true, |a| t.account_name == a))
                .map(|(i, _)| i)
                .collect();

            self.transactions_view.update_count(self.filtered_indices.len());
        }
    }

    fn load_allowances_for_month(&self, month: &str) -> HashMap<String, Decimal> {
        Connection::open(&self.db_path)
            .ok()
            .and_then(|conn| load_budget_allowances(&conn, month).ok())
            .unwrap_or_default()
    }

    fn reload_budget_allowances(&mut self) {
        let month = self.budget_view.as_ref()
            .map(|b| b.selected_month().to_string());
        if let Some(month) = month {
            let allowances = self.load_allowances_for_month(&month);
            if let Some(ref mut budget) = self.budget_view {
                budget.update_allowances(allowances, &self.all_transactions, &self.archived_account_names);
            }
        }
    }

    fn save_category_order(&self) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        save_category_order(&conn, &self.category_order)?;
        Ok(())
    }

    fn save_hidden_category(&self, category: &str, hidden: bool) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        if hidden {
            hide_category(&conn, category)?;
        } else {
            unhide_category(&conn, category)?;
        }
        Ok(())
    }

    fn selected_transaction(&self) -> Option<&Transaction> {
        self.transactions_view.selected_index()
            .and_then(|i| self.filtered_indices.get(i))
            .map(|&idx| &self.all_transactions[idx])
    }

    fn selected_transaction_mut(&mut self) -> Option<&mut Transaction> {
        self.transactions_view.selected_index()
            .and_then(|i| self.filtered_indices.get(i).copied())
            .map(|idx| &mut self.all_transactions[idx])
    }

    fn toggle_panel(&mut self) {
        self.panel_open = !self.panel_open;
        self.focus = if self.panel_open { Focus::Accounts } else { Focus::Main };
    }

    fn handle_action(&mut self, action: Action) -> Result<bool> {
        match action {
            Action::Quit => return Ok(true),

            Action::TogglePanel => self.toggle_panel(),
            Action::ClosePanel => {
                if self.category_panel_open {
                    self.category_panel_open = false;
                } else if self.panel_open {
                    self.panel_open = false;
                    self.focus = Focus::Main;
                }
            }
            Action::SwitchFocus => {
                self.focus = match self.focus {
                    Focus::Accounts => Focus::Main,
                    Focus::Main => Focus::Accounts,
                };
            }
            Action::SelectItem => {
                self.focus = Focus::Main;
            }

            Action::NavigateLeft => {
                match self.view_mode {
                    ViewMode::Budget => {
                        if self.focus == Focus::Main && self.panel_open {
                            self.focus = Focus::Accounts;
                        } else if let Some(ref mut budget) = self.budget_view {
                            budget.previous_month(&self.all_transactions, &self.archived_account_names);
                            self.reload_budget_allowances();
                            self.category_panel_scroll = 0;
                        }
                    }
                    _ => {
                        if self.panel_open && self.focus == Focus::Main {
                            self.focus = Focus::Accounts;
                        }
                    }
                }
            }
            Action::NavigateRight => {
                match self.view_mode {
                    ViewMode::Budget => {
                        if self.focus == Focus::Accounts {
                            self.focus = Focus::Main;
                        } else if let Some(ref mut budget) = self.budget_view {
                            budget.next_month(&self.all_transactions, &self.archived_account_names);
                            self.reload_budget_allowances();
                            self.category_panel_scroll = 0;
                        }
                    }
                    _ => {
                        if self.panel_open && self.focus == Focus::Accounts {
                            self.focus = Focus::Main;
                        }
                    }
                }
            }

            Action::MoveDown => {
                if matches!(self.view_mode, ViewMode::Budget) {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.move_down(&self.all_transactions, &self.archived_account_names);
                        self.category_order = budget.category_order.clone();
                        self.save_category_order()?;
                    }
                } else if self.focus == Focus::Accounts {
                    if self.account_panel.move_down() {
                        let conn = Connection::open(&self.db_path)?;
                        save_account_order(&conn, &self.account_panel.get_order())?;
                    }
                    self.update_filter();
                }
            }
            Action::MoveUp => {
                if matches!(self.view_mode, ViewMode::Budget) {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.move_up(&self.all_transactions, &self.archived_account_names);
                        self.category_order = budget.category_order.clone();
                        self.save_category_order()?;
                    }
                } else if self.focus == Focus::Accounts {
                    if self.account_panel.move_up() {
                        let conn = Connection::open(&self.db_path)?;
                        save_account_order(&conn, &self.account_panel.get_order())?;
                    }
                    self.update_filter();
                }
            }

            Action::ToggleArchive => {
                if self.focus == Focus::Accounts {
                    if let Some(account_name) = self.account_panel.selected_account().map(|s| s.to_string()) {
                        let conn = Connection::open(&self.db_path)?;
                        if self.archived_account_names.contains(&account_name) {
                            unarchive_account(&conn, &account_name)?;
                            self.archived_account_names.retain(|n| n != &account_name);
                            self.account_panel.unarchive_selected();
                        } else {
                            archive_account(&conn, &account_name)?;
                            self.archived_account_names.push(account_name);
                            self.account_panel.archive_selected();
                        }
                    }
                }
            }

            Action::OpenCategoryPicker => {
                let conn = Connection::open(&self.db_path)?;
                let categories = load_categories(&conn)?;
                self.active_modal = ActiveModal::CategoryPicker(CategoryPickerModal::new(categories));
            }
            Action::ApplyCategory(category) => {
                if let Some(transaction) = self.selected_transaction() {
                    let conn = Connection::open(&self.db_path)?;
                    update_user_category(&conn, &transaction.id, &category)?;
                }
                if let Some(transaction) = self.selected_transaction_mut() {
                    transaction.user_category = Some(category);
                }
                self.active_modal = ActiveModal::None;
            }

            Action::ToggleCleared => {
                if let Some(transaction) = self.selected_transaction() {
                    if !transaction.reconciled {
                        let new_cleared = !transaction.cleared;
                        let conn = Connection::open(&self.db_path)?;
                        set_transaction_cleared(&conn, &transaction.id, new_cleared)?;
                    }
                }
                if let Some(transaction) = self.selected_transaction_mut() {
                    if !transaction.reconciled {
                        transaction.cleared = !transaction.cleared;
                    }
                }
            }

            Action::OpenReconciliation => {
                let accounts: Vec<String> = self.account_panel.active_accounts
                    .iter()
                    .map(|a| a.name.clone())
                    .collect();
                self.active_modal = ActiveModal::AccountPicker(AccountPicker::new(accounts));
            }
            Action::StartReconciliation(account_name) => {
                let conn = Connection::open(&self.db_path)?;
                let cleared_balance = get_cleared_balance(&conn, &account_name)?;
                let reconciled_balance = get_reconciled_balance(&conn, &account_name)?;
                self.active_modal = ActiveModal::Reconciliation(ReconciliationModal::new(
                    account_name,
                    cleared_balance,
                    reconciled_balance,
                ));
            }
            Action::FinishReconciliation => {
                if let ActiveModal::Reconciliation(ref state) = self.active_modal {
                    let conn = Connection::open(&self.db_path)?;
                    let count = reconcile_account(&conn, &state.account_name)?;
                    if count > 0 {
                        for t in &mut self.all_transactions {
                            if t.account_name == state.account_name && t.cleared && !t.reconciled {
                                t.reconciled = true;
                            }
                        }
                    }
                }
                self.active_modal = ActiveModal::None;
            }

            Action::OpenHeaderEditor => {
                self.active_modal = ActiveModal::HeaderEditor(HeaderEditorModal::new());
            }
            Action::DeleteHeader => {
                if let Some(ref mut budget) = self.budget_view {
                    if budget.delete_header(&self.all_transactions, &self.archived_account_names) {
                        self.category_order = budget.category_order.clone();
                        self.save_category_order()?;
                    }
                }
            }
            Action::OpenAllowanceEditor => {
                if let Some(ref budget) = self.budget_view {
                    if let Some(category) = budget.selected_category() {
                        let stats = calculate_category_stats(
                            &self.all_transactions,
                            category,
                            &self.archived_account_names,
                        );
                        let last_month_allowance = budget.allowances.get(category).copied();
                        self.active_modal = ActiveModal::AllowanceEditor(AllowanceEditorModal::new(
                            category.to_string(),
                            stats.avg_12_months,
                            stats.avg_6_months,
                            stats.avg_3_months,
                            last_month_allowance,
                        ));
                    }
                }
            }
            Action::SetAllowance(category, amount) => {
                if let Some(ref mut budget) = self.budget_view {
                    let month = budget.selected_month().to_string();
                    budget.set_allowance(&category, amount);
                    if let Ok(conn) = Connection::open(&self.db_path) {
                        let _ = save_budget_allowance(&conn, &category, &month, amount);
                    }
                }
                self.active_modal = ActiveModal::None;
            }
            Action::ToggleHidden => {
                if let Some(ref mut budget) = self.budget_view {
                    if let Some(category) = budget.selected_category().map(|s| s.to_string()) {
                        let is_now_hidden = budget.toggle_hidden(&category, &self.all_transactions, &self.archived_account_names);
                        self.hidden_categories = budget.hidden_categories.clone();
                        self.save_hidden_category(&category, is_now_hidden)?;
                    }
                }
            }
            Action::ToggleCategoryPanel => {
                if self.budget_view.as_ref().and_then(|b| b.selected_category()).is_some() {
                    self.category_panel_open = !self.category_panel_open;
                    self.category_panel_scroll = 0;
                }
            }

            Action::OpenScheduleEditor => {
                let categories = Connection::open(&self.db_path)
                    .ok()
                    .and_then(|conn| load_categories(&conn).ok())
                    .unwrap_or_default();
                self.active_modal = ActiveModal::ScheduleEditor(ScheduleEditorModal::new(categories));
            }
            Action::EditSchedule => {
                if let Some(ref schedule_view) = self.schedule_view {
                    if let Some(schedule) = schedule_view.selected() {
                        let categories = Connection::open(&self.db_path)
                            .ok()
                            .and_then(|conn| load_categories(&conn).ok())
                            .unwrap_or_default();
                        self.active_modal = ActiveModal::ScheduleEditor(
                            ScheduleEditorModal::from_schedule(schedule, categories),
                        );
                    }
                }
            }
            Action::SaveSchedule => {
                if let ActiveModal::ScheduleEditor(ref editor) = self.active_modal {
                    if let Some(schedule) = editor.to_scheduled_transaction() {
                        if let Ok(conn) = Connection::open(&self.db_path) {
                            if save_scheduled_transaction(&conn, &schedule).is_ok() {
                                if let Some(ref mut schedule_view) = self.schedule_view {
                                    if editor.id.is_some() {
                                        if let Ok(schedules) = load_scheduled_transactions(&conn) {
                                            schedule_view.refresh(schedules);
                                        }
                                    } else {
                                        schedule_view.add(schedule);
                                    }
                                }
                            }
                        }
                    }
                }
                self.active_modal = ActiveModal::None;
            }
            Action::DeleteSchedule => {
                if let Some(ref mut schedule_view) = self.schedule_view {
                    if let Some(id) = schedule_view.delete_selected() {
                        if let Ok(conn) = Connection::open(&self.db_path) {
                            let _ = delete_scheduled_transaction(&conn, &id);
                        }
                    }
                }
            }
            Action::OpenTransactionMatcher => {
                if let Some(ref schedule_view) = self.schedule_view {
                    if let Some(schedule) = schedule_view.selected() {
                        if let Ok(conn) = Connection::open(&self.db_path) {
                            if let Ok(candidates) = get_candidate_transactions(&conn, schedule) {
                                self.active_modal = ActiveModal::TransactionMatcher(
                                    TransactionMatcherModal::new(schedule.id.clone(), candidates),
                                );
                            }
                        }
                    }
                }
            }
            Action::MatchTransaction(schedule_id, transaction_id) => {
                if let Ok(conn) = Connection::open(&self.db_path) {
                    let _ = save_schedule_match(&conn, &schedule_id, &transaction_id);

                    if let Some(ref schedule_view) = self.schedule_view {
                        if let Some(schedule) = schedule_view.schedules.iter().find(|s| s.id == schedule_id) {
                            if let Some(next_date) = schedule.recurrence.calculate_next_date(&schedule.next_date) {
                                let _ = update_schedule_next_date(&conn, &schedule_id, &next_date);
                            } else {
                                let _ = delete_scheduled_transaction(&conn, &schedule_id);
                            }
                        }
                    }

                    if let Some(ref mut schedule_view) = self.schedule_view {
                        if let Ok(schedules) = load_scheduled_transactions(&conn) {
                            schedule_view.refresh(schedules);
                        }
                    }
                }
                self.active_modal = ActiveModal::None;
            }

            Action::Noop | Action::NavigateUp | Action::NavigateDown | Action::PageUp
            | Action::PageDown | Action::Home | Action::End => {}
        }
        Ok(false)
    }

    fn handle_mouse(&mut self, mouse: crossterm::event::MouseEvent, term_width: u16) {
        let left_border = if self.panel_open { self.left_panel_width } else { 0 };
        let right_border = if self.category_panel_open {
            term_width.saturating_sub(self.right_panel_width)
        } else {
            term_width
        };

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if self.panel_open && (mouse.column == left_border || mouse.column == left_border.saturating_sub(1)) {
                    self.drag_state = DragState::LeftPanel;
                } else if self.category_panel_open && (mouse.column == right_border || mouse.column == right_border + 1) {
                    self.drag_state = DragState::RightPanel;
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                match self.drag_state {
                    DragState::LeftPanel => {
                        self.left_panel_width = mouse.column.max(MIN_PANEL_WIDTH).min(MAX_PANEL_WIDTH);
                    }
                    DragState::RightPanel => {
                        self.right_panel_width = term_width.saturating_sub(mouse.column).max(MIN_PANEL_WIDTH).min(MAX_PANEL_WIDTH);
                    }
                    DragState::None => {}
                }
            }
            MouseEventKind::Up(MouseButton::Left) => {
                self.drag_state = DragState::None;
            }
            _ => {}
        }
    }

    pub fn run(mut self, mut terminal: DefaultTerminal) -> Result<()> {
        loop {
            terminal.draw(|frame| self.draw(frame))?;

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
                        let result = match &mut self.active_modal {
                            ActiveModal::CategoryPicker(modal) => modal.handle_key(key, &dummy_state()),
                            ActiveModal::HeaderEditor(modal) => {
                                let result = modal.handle_key(key, &dummy_state());
                                if let ModalResult::Action(Action::ApplyCategory(name)) = &result {
                                    if let Some(ref mut budget) = self.budget_view {
                                        budget.add_header(name.clone(), &self.all_transactions, &self.archived_account_names);
                                        self.category_order = budget.category_order.clone();
                                        let _ = self.save_category_order();
                                    }
                                    ModalResult::Close
                                } else {
                                    result
                                }
                            }
                            ActiveModal::AllowanceEditor(modal) => modal.handle_key(key, &dummy_state()),
                            ActiveModal::ScheduleEditor(modal) => modal.handle_key(key, &dummy_state()),
                            ActiveModal::TransactionMatcher(modal) => modal.handle_key(key, &dummy_state()),
                            ActiveModal::Reconciliation(modal) => modal.handle_key(key, &dummy_state()),
                            ActiveModal::AccountPicker(picker) => {
                                match key.code {
                                    KeyCode::Esc => ModalResult::Close,
                                    KeyCode::Enter => {
                                        if let Some(account) = picker.selected() {
                                            ModalResult::Action(Action::StartReconciliation(account.to_string()))
                                        } else {
                                            ModalResult::Continue
                                        }
                                    }
                                    KeyCode::Down | KeyCode::Tab => {
                                        picker.next();
                                        ModalResult::Continue
                                    }
                                    KeyCode::Up | KeyCode::BackTab => {
                                        picker.previous();
                                        ModalResult::Continue
                                    }
                                    _ => {
                                        picker.handle_key(key.code);
                                        ModalResult::Continue
                                    }
                                }
                            }
                            ActiveModal::None => ModalResult::Continue,
                        };

                        match result {
                            ModalResult::Close => {
                                self.active_modal = ActiveModal::None;
                            }
                            ModalResult::Action(action) => {
                                if self.handle_action(action)? {
                                    break;
                                }
                            }
                            ModalResult::Continue => {}
                        }
                        continue;
                    }

                    if key.code == KeyCode::Char('e') && key.modifiers.contains(KeyModifiers::CONTROL) {
                        self.toggle_panel();
                        continue;
                    }

                    let action = match key.code {
                        KeyCode::Char('q') => Action::Quit,
                        KeyCode::Esc => Action::ClosePanel,
                        KeyCode::Tab | KeyCode::BackTab if self.panel_open => Action::SwitchFocus,

                        KeyCode::Char('h') | KeyCode::Left => Action::NavigateLeft,
                        KeyCode::Char('l') | KeyCode::Right => Action::NavigateRight,

                        _ => {
                            if self.focus == Focus::Accounts {
                                let _ = self.handle_account_panel_key(key);
                                Action::Noop
                            } else {
                                match self.view_mode {
                                    ViewMode::Transactions => self.handle_transactions_key(key),
                                    ViewMode::Budget => self.handle_budget_key(key),
                                    ViewMode::Schedule => self.handle_schedule_key(key),
                                }
                            }
                        }
                    };

                    if self.handle_action(action)? {
                        break;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn handle_account_panel_key(&mut self, key: event::KeyEvent) -> Action {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                self.account_panel.next();
                self.update_filter();
                Action::Noop
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.account_panel.previous();
                self.update_filter();
                Action::Noop
            }
            KeyCode::Char('J') => Action::MoveDown,
            KeyCode::Char('K') => Action::MoveUp,
            KeyCode::Enter => Action::SelectItem,
            KeyCode::Char('a') => Action::ToggleArchive,
            _ => Action::Noop,
        }
    }

    fn handle_transactions_key(&mut self, key: event::KeyEvent) -> Action {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                self.transactions_view.navigate_down(self.filtered_indices.len());
                Action::Noop
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.transactions_view.navigate_up();
                Action::Noop
            }
            KeyCode::Char('d') | KeyCode::PageDown => {
                self.transactions_view.page_down(self.filtered_indices.len(), 10);
                Action::Noop
            }
            KeyCode::Char('u') | KeyCode::PageUp => {
                self.transactions_view.page_up(10);
                Action::Noop
            }
            KeyCode::Char('g') | KeyCode::Home => {
                self.transactions_view.home();
                Action::Noop
            }
            KeyCode::Char('G') | KeyCode::End => {
                self.transactions_view.end(self.filtered_indices.len());
                Action::Noop
            }
            KeyCode::Char('c') => Action::OpenCategoryPicker,
            KeyCode::Char(' ') => Action::ToggleCleared,
            KeyCode::Char('R') => Action::OpenReconciliation,
            _ => Action::Noop,
        }
    }

    fn handle_budget_key(&mut self, key: event::KeyEvent) -> Action {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if let Some(ref mut budget) = self.budget_view {
                    budget.next();
                }
                self.category_panel_scroll = 0;
                Action::Noop
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if let Some(ref mut budget) = self.budget_view {
                    budget.previous();
                }
                self.category_panel_scroll = 0;
                Action::Noop
            }
            KeyCode::Char('J') => Action::MoveDown,
            KeyCode::Char('K') => Action::MoveUp,
            KeyCode::Char('n') => Action::OpenHeaderEditor,
            KeyCode::Char('x') => Action::DeleteHeader,
            KeyCode::Char('b') => Action::OpenAllowanceEditor,
            KeyCode::Char('H') => Action::ToggleHidden,
            KeyCode::Enter => Action::ToggleCategoryPanel,
            _ => Action::Noop,
        }
    }

    fn handle_schedule_key(&mut self, key: event::KeyEvent) -> Action {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if let Some(ref mut schedule) = self.schedule_view {
                    schedule.next();
                }
                Action::Noop
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if let Some(ref mut schedule) = self.schedule_view {
                    schedule.previous();
                }
                Action::Noop
            }
            KeyCode::Char('n') => Action::OpenScheduleEditor,
            KeyCode::Char('e') => Action::EditSchedule,
            KeyCode::Char('d') | KeyCode::Char('x') => Action::DeleteSchedule,
            KeyCode::Char('m') => Action::OpenTransactionMatcher,
            _ => Action::Noop,
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let main_layout = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).split(area);

        match self.view_mode {
            ViewMode::Transactions => {
                if self.panel_open {
                    let h_layout = Layout::horizontal([
                        Constraint::Length(self.left_panel_width),
                        Constraint::Min(0),
                    ]).split(main_layout[0]);
                    self.render_account_panel(frame, h_layout[0]);
                    self.render_transactions(frame, h_layout[1]);
                } else {
                    self.render_transactions(frame, main_layout[0]);
                }
            }
            ViewMode::Budget => {
                match (self.panel_open, self.category_panel_open) {
                    (true, true) => {
                        let h_layout = Layout::horizontal([
                            Constraint::Length(self.left_panel_width),
                            Constraint::Min(0),
                            Constraint::Length(self.right_panel_width),
                        ]).split(main_layout[0]);
                        self.render_account_panel(frame, h_layout[0]);
                        self.render_budget(frame, h_layout[1]);
                        self.render_category_detail(frame, h_layout[2]);
                    }
                    (true, false) => {
                        let h_layout = Layout::horizontal([
                            Constraint::Length(self.left_panel_width),
                            Constraint::Min(0),
                        ]).split(main_layout[0]);
                        self.render_account_panel(frame, h_layout[0]);
                        self.render_budget(frame, h_layout[1]);
                    }
                    (false, true) => {
                        let h_layout = Layout::horizontal([
                            Constraint::Min(0),
                            Constraint::Length(self.right_panel_width),
                        ]).split(main_layout[0]);
                        self.render_budget(frame, h_layout[0]);
                        self.render_category_detail(frame, h_layout[1]);
                    }
                    (false, false) => {
                        self.render_budget(frame, main_layout[0]);
                    }
                }
            }
            ViewMode::Schedule => {
                if self.panel_open {
                    let h_layout = Layout::horizontal([
                        Constraint::Length(self.left_panel_width),
                        Constraint::Min(0),
                    ]).split(main_layout[0]);
                    self.render_account_panel(frame, h_layout[0]);
                    self.render_schedule(frame, h_layout[1]);
                } else {
                    self.render_schedule(frame, main_layout[0]);
                }
            }
        }

        self.render_footer(frame, main_layout[1]);
        self.render_modal(frame, area);
    }

    fn render_account_panel(&mut self, frame: &mut Frame, area: ratatui::layout::Rect) {
        self.account_panel.render(frame, area, &dummy_state(), self.focus == Focus::Accounts);
    }

    fn render_transactions(&mut self, frame: &mut Frame, area: ratatui::layout::Rect) {
        let state = create_temp_state(&self.all_transactions, &self.filtered_indices);
        self.transactions_view.render(frame, area, &state, self.focus == Focus::Main);
    }

    fn render_budget(&mut self, frame: &mut Frame, area: ratatui::layout::Rect) {
        if let Some(ref mut budget) = self.budget_view {
            budget.render(frame, area, &dummy_state(), self.focus == Focus::Main);
        }
    }

    fn render_schedule(&mut self, frame: &mut Frame, area: ratatui::layout::Rect) {
        if let Some(ref schedule) = self.schedule_view {
            schedule.render(frame, area, &dummy_state(), self.focus == Focus::Main);
        }
    }

    fn render_category_detail(&self, frame: &mut Frame, area: ratatui::layout::Rect) {
        use ratatui::{
            style::{Color, Style},
            text::Line,
            widgets::{Block, Borders, List, ListItem, Paragraph, Sparkline},
        };
        use rust_decimal::prelude::ToPrimitive;

        let Some(ref budget) = self.budget_view else { return };
        let Some(category) = budget.selected_category() else { return };

        let border_style = Style::new().fg(Color::Cyan);
        let (display_name, title_style) = if category.is_empty() {
            ("Uncategorized", Style::new().bold().fg(Color::Red))
        } else {
            (category, Style::new().bold())
        };

        let stats = calculate_category_stats(&self.all_transactions, category, &self.archived_account_names);

        let layout = Layout::vertical([
            Constraint::Length(7),
            Constraint::Length(5),
            Constraint::Min(5),
        ]).split(area);

        let stats_block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(format!(" {} ", truncate(display_name, 30)))
            .title_style(title_style);

        let stats_text = vec![
            Line::from(format!(" Avg (all):   {:>10.2}", stats.avg_all_time)),
            Line::from(format!(" Avg (12mo):  {:>10.2}", stats.avg_12_months)),
            Line::from(format!(" Avg (6mo):   {:>10.2}", stats.avg_6_months)),
            Line::from(format!(" Avg (3mo):   {:>10.2}", stats.avg_3_months)),
        ];
        let stats_para = Paragraph::new(stats_text).block(stats_block);
        frame.render_widget(stats_para, layout[0]);

        let sparkline_block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(" Spending History ")
            .title_style(Style::new().bold());

        let spending_data: Vec<u64> = stats.monthly_data
            .iter()
            .rev()
            .take(12)
            .rev()
            .map(|(_, _, s)| (*s * Decimal::from(100)).to_u64().unwrap_or(0))
            .collect();

        let sparkline = Sparkline::default()
            .block(sparkline_block)
            .data(&spending_data)
            .style(Style::default().fg(Color::Red));
        frame.render_widget(sparkline, layout[1]);

        let selected_month = budget.selected_month();
        let transactions: Vec<&Transaction> = self.all_transactions
            .iter()
            .filter(|t| {
                !self.archived_account_names.contains(&t.account_name)
                    && t.display_category() == category
                    && t.date.get(0..7).unwrap_or("") == selected_month
            })
            .collect();

        let tx_block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(format!(" Transactions ({}) ", selected_month))
            .title_style(Style::new().bold());

        let tx_inner = tx_block.inner(layout[2]);
        frame.render_widget(tx_block, layout[2]);

        let visible_height = tx_inner.height as usize;
        let scroll = self.category_panel_scroll.min(transactions.len().saturating_sub(visible_height));

        let tx_items: Vec<ListItem> = transactions
            .iter()
            .skip(scroll)
            .take(visible_height)
            .map(|t| {
                let date = t.date.get(0..10).unwrap_or(&t.date);
                let amount_style = if t.amount < Decimal::ZERO {
                    Style::new().fg(Color::Red)
                } else {
                    Style::new().fg(Color::Green)
                };
                let line = Line::from(vec![
                    ratatui::text::Span::raw(format!("{} ", date)),
                    ratatui::text::Span::styled(format!("{:>8.2} ", t.amount), amount_style),
                    ratatui::text::Span::raw(truncate(&t.description, 20)),
                ]);
                ListItem::new(line)
            })
            .collect();

        let tx_list = List::new(tx_items);
        frame.render_widget(tx_list, tx_inner);
    }

    fn render_footer(&self, frame: &mut Frame, area: ratatui::layout::Rect) {
        let help_text = if !matches!(self.active_modal, ActiveModal::None) {
            match &self.active_modal {
                ActiveModal::CategoryPicker(m) => m.help_text(),
                ActiveModal::HeaderEditor(m) => m.help_text(),
                ActiveModal::AllowanceEditor(m) => m.help_text(),
                ActiveModal::ScheduleEditor(m) => m.help_text(),
                ActiveModal::TransactionMatcher(m) => m.help_text(),
                ActiveModal::Reconciliation(m) => m.help_text(),
                ActiveModal::AccountPicker(_) => " Type to search | ↑/↓: select | Enter: reconcile | Esc: cancel",
                ActiveModal::None => "",
            }
        } else {
            match self.view_mode {
                ViewMode::Transactions => {
                    " j/k: navigate | Space: clear | R: reconcile | c: category | Ctrl+e: accounts | q: quit"
                }
                ViewMode::Budget => {
                    " j/k: navigate | h/l: month | Enter: details | b: allowance | n: header | Ctrl+e: accounts | q: quit"
                }
                ViewMode::Schedule => {
                    " j/k: navigate | n: new | e: edit | d: delete | m: match | Ctrl+e: accounts | q: quit"
                }
            }
        };
        Footer::render(frame, area, help_text);
    }

    fn render_modal(&mut self, frame: &mut Frame, area: ratatui::layout::Rect) {
        match &mut self.active_modal {
            ActiveModal::CategoryPicker(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::HeaderEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::AllowanceEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::ScheduleEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TransactionMatcher(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::Reconciliation(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::AccountPicker(picker) => {
                render_account_picker_popup(frame, area, picker);
            }
            ActiveModal::None => {}
        }
    }
}

fn render_account_picker_popup(frame: &mut Frame, area: ratatui::layout::Rect, picker: &mut AccountPicker) {
    use ratatui::{
        style::{Color, Modifier, Style},
        text::Line,
        widgets::{Block, Borders, Clear, List, ListItem, Paragraph},
    };

    let popup_width = 50.min(area.width.saturating_sub(4));
    let popup_height = 15.min(area.height.saturating_sub(4));

    let popup_area = ratatui::layout::Rect {
        x: (area.width - popup_width) / 2,
        y: (area.height - popup_height) / 2,
        width: popup_width,
        height: popup_height,
    };

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Cyan))
        .title(" Select Account to Reconcile ")
        .title_style(Style::new().bold().fg(Color::Cyan));

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let layout = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(1),
    ]).split(inner);

    let input_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Yellow))
        .title(" Search ");

    let input_text = Paragraph::new(picker.input.text.as_str())
        .block(input_block);
    frame.render_widget(input_text, layout[0]);

    let cursor_x = layout[0].x + 1 + picker.input.cursor_pos as u16;
    let cursor_y = layout[0].y + 1;
    frame.set_cursor_position((cursor_x, cursor_y));

    let items: Vec<ListItem> = picker.filtered
        .iter()
        .take(popup_height.saturating_sub(5) as usize)
        .map(|acc| ListItem::new(Line::from(acc.as_str())))
        .collect();

    let list = List::new(items)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
        .highlight_symbol("> ");

    frame.render_stateful_widget(list, layout[1], &mut picker.list_state);
}

fn dummy_state() -> crate::state::AppState {
    crate::state::AppState::new(vec![], vec![], vec![], vec![], vec![], vec![], vec![], PathBuf::new())
}

fn create_temp_state(transactions: &[Transaction], filtered: &[usize]) -> crate::state::AppState {
    let mut state = crate::state::AppState::new(transactions.to_vec(), vec![], vec![], vec![], vec![], vec![], vec![], PathBuf::new());
    state.filtered_indices = filtered.to_vec();
    state
}

pub struct CategoryStats {
    pub avg_all_time: Decimal,
    pub avg_12_months: Decimal,
    pub avg_6_months: Decimal,
    pub avg_3_months: Decimal,
    pub monthly_data: Vec<(String, Decimal, Decimal)>,
}

pub fn calculate_category_stats(transactions: &[Transaction], category: &str, archived: &[String]) -> CategoryStats {
    let mut monthly_data: HashMap<String, (Decimal, Decimal)> = HashMap::new();

    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        if t.display_category() != category {
            continue;
        }
        let month = t.date.get(0..7).unwrap_or("").to_string();
        let (income, spending) = monthly_data.entry(month).or_insert((Decimal::ZERO, Decimal::ZERO));
        if t.amount >= Decimal::ZERO {
            *income += t.amount;
        } else {
            *spending += t.amount.abs();
        }
    }

    let mut months: Vec<_> = monthly_data.keys().cloned().collect();
    months.sort();

    let monthly_spending: Vec<(String, Decimal, Decimal)> = months
        .iter()
        .map(|m| {
            let (income, spending) = monthly_data.get(m).copied().unwrap_or((Decimal::ZERO, Decimal::ZERO));
            (m.clone(), income, spending)
        })
        .collect();

    let all_spending: Vec<Decimal> = monthly_spending.iter().map(|(_, _, s)| *s).collect();
    let avg_all_time = if all_spending.is_empty() {
        Decimal::ZERO
    } else {
        all_spending.iter().sum::<Decimal>() / Decimal::from(all_spending.len())
    };

    let last_12: Vec<Decimal> = all_spending.iter().rev().take(12).copied().collect();
    let avg_12_months = if last_12.is_empty() {
        Decimal::ZERO
    } else {
        last_12.iter().sum::<Decimal>() / Decimal::from(last_12.len())
    };

    let last_6: Vec<Decimal> = all_spending.iter().rev().take(6).copied().collect();
    let avg_6_months = if last_6.is_empty() {
        Decimal::ZERO
    } else {
        last_6.iter().sum::<Decimal>() / Decimal::from(last_6.len())
    };

    let last_3: Vec<Decimal> = all_spending.iter().rev().take(3).copied().collect();
    let avg_3_months = if last_3.is_empty() {
        Decimal::ZERO
    } else {
        last_3.iter().sum::<Decimal>() / Decimal::from(last_3.len())
    };

    CategoryStats {
        avg_all_time,
        avg_12_months,
        avg_6_months,
        avg_3_months,
        monthly_data: monthly_spending,
    }
}
