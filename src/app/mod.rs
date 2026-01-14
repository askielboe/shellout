mod handlers;
mod keys;
mod render;

use std::collections::HashMap;
use std::path::PathBuf;

use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{layout::{Constraint, Layout}, DefaultTerminal, Frame};
use rust_decimal::Decimal;
use rusqlite::Connection;

use crate::components::{AccountPanel, BudgetView, ScheduleView, TransactionsView};
use crate::db::{load_budget_allowances, load_category_targets, save_category_order, hide_category, unhide_category};
use crate::models::{Account, CategoryTarget, ScheduledTransaction, Transaction};
use crate::modals::{
    AllowanceEditorModal, CategoryPickerModal, HeaderEditorModal, HelpModal,
    ReconciliationModal, ScheduleEditorModal, TargetEditorModal, TransactionMatcherModal,
    TransactionSearchModal,
};
use crate::picker::AccountPicker;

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

pub(crate) enum ActiveModal {
    None,
    CategoryPicker(CategoryPickerModal),
    AccountPicker(AccountPicker),
    HeaderEditor(HeaderEditorModal),
    AllowanceEditor(AllowanceEditorModal),
    ScheduleEditor(ScheduleEditorModal),
    TransactionMatcher(TransactionMatcherModal),
    Reconciliation(ReconciliationModal),
    TargetEditor(TargetEditorModal),
    TransactionSearch(TransactionSearchModal),
    Help(HelpModal),
}

enum DragState {
    None,
    LeftPanel,
    RightPanel,
}

pub struct App {
    pub(crate) all_transactions: Vec<Transaction>,
    pub(crate) filtered_indices: Vec<usize>,
    pub(crate) archived_account_names: Vec<String>,
    pub(crate) category_order: Vec<String>,
    pub(crate) hidden_categories: Vec<String>,
    pub(crate) db_path: PathBuf,

    pub(crate) view_mode: ViewMode,
    pub(crate) focus: Focus,
    pub(crate) panel_open: bool,
    pub(crate) category_panel_open: bool,
    pub(crate) category_panel_scroll: usize,

    pub(crate) transactions_view: TransactionsView,
    pub(crate) account_panel: AccountPanel,
    pub(crate) budget_view: Option<BudgetView>,
    pub(crate) schedule_view: Option<ScheduleView>,

    pub(crate) active_modal: ActiveModal,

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

    pub(crate) fn update_filter(&mut self) {
        if self.account_panel.is_budget_selected() {
            self.view_mode = ViewMode::Budget;
            let previous_month = self.budget_view.as_ref().map(|bv| bv.selected_month().to_string());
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
            let schedules = self.schedule_view.as_ref().map(|sv| sv.schedules.clone()).unwrap_or_default();
            let targets = self.load_targets();
            self.budget_view = Some(BudgetView::new(
                &self.all_transactions,
                &self.archived_account_names,
                self.category_order.clone(),
                allowances,
                self.hidden_categories.clone(),
                schedules,
                targets,
            ));
            if let Some(ref prev_month) = previous_month {
                if let Some(ref mut bv) = self.budget_view {
                    bv.go_to_month(prev_month, &self.all_transactions, &self.archived_account_names);
                }
            }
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

    pub(crate) fn load_allowances_for_month(&self, month: &str) -> HashMap<String, Decimal> {
        Connection::open(&self.db_path)
            .ok()
            .and_then(|conn| load_budget_allowances(&conn, month).ok())
            .unwrap_or_default()
    }

    pub(crate) fn load_targets(&self) -> Vec<CategoryTarget> {
        Connection::open(&self.db_path)
            .ok()
            .and_then(|conn| load_category_targets(&conn).ok())
            .unwrap_or_default()
    }

    pub(crate) fn reload_budget_allowances(&mut self) {
        let month = self.budget_view.as_ref()
            .map(|b| b.selected_month().to_string());
        if let Some(month) = month {
            let allowances = self.load_allowances_for_month(&month);
            if let Some(ref mut budget) = self.budget_view {
                budget.update_allowances(allowances, &self.all_transactions, &self.archived_account_names);
            }
        }
    }

    pub(crate) fn reload_targets(&mut self) {
        let targets = self.load_targets();
        if let Some(ref mut budget) = self.budget_view {
            budget.update_targets(targets, &self.all_transactions, &self.archived_account_names);
        }
    }

    pub(crate) fn save_category_order(&self) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        save_category_order(&conn, &self.category_order)?;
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

    pub(crate) fn selected_transaction(&self) -> Option<&Transaction> {
        self.transactions_view.selected_index()
            .and_then(|i| self.filtered_indices.get(i))
            .map(|&idx| &self.all_transactions[idx])
    }

    pub(crate) fn selected_transaction_mut(&mut self) -> Option<&mut Transaction> {
        self.transactions_view.selected_index()
            .and_then(|i| self.filtered_indices.get(i).copied())
            .map(|idx| &mut self.all_transactions[idx])
    }

    pub(crate) fn toggle_panel(&mut self) {
        self.panel_open = !self.panel_open;
        self.focus = if self.panel_open { Focus::Accounts } else { Focus::Main };
    }

    pub(crate) fn with_db<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> Result<T>,
    {
        let conn = Connection::open(&self.db_path)?;
        f(&conn)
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
                        if self.handle_modal_key(key)? {
                            break;
                        }
                        continue;
                    }

                    if key.code == KeyCode::Char('e') && key.modifiers.contains(KeyModifiers::CONTROL) {
                        self.toggle_panel();
                        continue;
                    }

                    let action = self.map_key_to_action(key);
                    if self.handle_action(action)? {
                        break;
                    }
                }
                _ => {}
            }
        }
        Ok(())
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
}

pub(crate) fn dummy_state() -> crate::state::AppState {
    crate::state::AppState::new(vec![], vec![], vec![], vec![], vec![], vec![], vec![], PathBuf::new())
}

pub(crate) fn create_temp_state(transactions: &[Transaction], filtered: &[usize]) -> crate::state::AppState {
    let mut state = crate::state::AppState::new(transactions.to_vec(), vec![], vec![], vec![], vec![], vec![], vec![], PathBuf::new());
    state.filtered_indices = filtered.to_vec();
    state
}
