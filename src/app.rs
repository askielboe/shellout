use std::collections::HashMap;
use std::path::PathBuf;

use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};

use crate::action::Action;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Text},
    widgets::{Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Sparkline, Table, TableState},
    DefaultTerminal, Frame,
};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use rusqlite::Connection;

use crate::budget::{calculate_category_stats, BudgetView};
use crate::db::{archive_account, delete_scheduled_transaction, get_candidate_transactions, get_cleared_balance, get_reconciled_balance, hide_category, load_budget_allowances, load_categories, load_scheduled_transactions, reconcile_account, save_account_order, save_budget_allowance, save_category_order, save_schedule_match, save_scheduled_transaction, set_transaction_cleared, unarchive_account, unhide_category, update_schedule_next_date, update_user_category};
use crate::input::TextInput;
use crate::models::{Account, Recurrence, ScheduledTransaction, Transaction};
use crate::picker::{AccountPicker, CategoryPicker};
use crate::schedule::ScheduleView;

pub struct ReconciliationState {
    pub account_name: String,
    pub input: String,
    pub cleared_balance: Decimal,
    pub reconciled_balance: Decimal,
}

const DEFAULT_PANEL_WIDTH: u16 = 30;
const DEFAULT_CATEGORY_PANEL_WIDTH: u16 = 45;
const MIN_PANEL_WIDTH: u16 = 20;
const MAX_PANEL_WIDTH: u16 = 60;

#[derive(Clone, Copy, PartialEq)]
pub enum DragState {
    None,
    LeftPanel,
    RightPanel,
}
const MONTH_TAB_WIDTH: usize = 10;
const AMOUNT_COLUMN_WIDTH: u16 = 12;

pub enum AllowanceOption {
    Avg12Mo(Decimal),
    Avg6Mo(Decimal),
    Avg3Mo(Decimal),
    LastMonth(Decimal),
    Manual,
}

impl AllowanceOption {
    fn label(&self) -> &'static str {
        match self {
            AllowanceOption::Avg12Mo(_) => "Avg (12mo)",
            AllowanceOption::Avg6Mo(_) => "Avg (6mo)",
            AllowanceOption::Avg3Mo(_) => "Avg (3mo)",
            AllowanceOption::LastMonth(_) => "Last month",
            AllowanceOption::Manual => "Manual",
        }
    }

    fn value(&self) -> Option<Decimal> {
        match self {
            AllowanceOption::Avg12Mo(v) => Some(*v),
            AllowanceOption::Avg6Mo(v) => Some(*v),
            AllowanceOption::Avg3Mo(v) => Some(*v),
            AllowanceOption::LastMonth(v) => Some(*v),
            AllowanceOption::Manual => None,
        }
    }
}

pub struct AllowanceHelper {
    pub category: String,
    pub options: Vec<AllowanceOption>,
    pub selected: usize,
    pub manual_input: String,
}

impl AllowanceHelper {
    pub fn new(category: String, avg_12: Decimal, avg_6: Decimal, avg_3: Decimal, last_month: Option<Decimal>) -> Self {
        let mut options = vec![
            AllowanceOption::Avg12Mo(avg_12),
            AllowanceOption::Avg6Mo(avg_6),
            AllowanceOption::Avg3Mo(avg_3),
        ];
        if let Some(lm) = last_month {
            options.push(AllowanceOption::LastMonth(lm));
        }
        options.push(AllowanceOption::Manual);
        Self {
            category,
            options,
            selected: 0,
            manual_input: String::new(),
        }
    }

    pub fn next(&mut self) {
        if self.selected + 1 < self.options.len() {
            self.selected += 1;
        }
    }

    pub fn previous(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    pub fn selected_value(&self) -> Option<Decimal> {
        match &self.options[self.selected] {
            AllowanceOption::Manual => self.manual_input.parse().ok(),
            opt => opt.value(),
        }
    }

    pub fn is_manual_selected(&self) -> bool {
        matches!(self.options[self.selected], AllowanceOption::Manual)
    }
}

pub enum Mode {
    Normal,
    CategoryEdit(CategoryPicker),
    HeaderEdit(TextInput),
    AllowanceEdit(AllowanceHelper),
    ScheduleEdit(ScheduleEditor),
    ScheduleMatch(TransactionMatcher),
    ReconcileAccountSelect(AccountPicker),
    Reconciling(ReconciliationState),
}

pub struct ScheduleEditor {
    pub id: Option<String>,
    pub description: String,
    pub category: String,
    pub amount: String,
    pub currency: String,
    pub recurrence: Recurrence,
    pub next_date: String,
    pub field_focus: ScheduleField,
    pub recurrence_picker_open: bool,
    pub recurrence_index: usize,
    pub category_picker: CategoryPicker,
    pub cursor_pos: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ScheduleField {
    Description,
    Category,
    Amount,
    Recurrence,
    NextDate,
}

impl ScheduleEditor {
    pub fn new(categories: Vec<String>) -> Self {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        Self {
            id: None,
            description: String::new(),
            category: String::new(),
            amount: String::new(),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Once,
            next_date: today,
            field_focus: ScheduleField::Description,
            recurrence_picker_open: false,
            recurrence_index: 0,
            category_picker: CategoryPicker::new(categories),
            cursor_pos: 0,
        }
    }

    pub fn from_schedule(schedule: &ScheduledTransaction, categories: Vec<String>) -> Self {
        let recurrence_options = Recurrence::all_options();
        let recurrence_index = recurrence_options.iter()
            .position(|r| r == &schedule.recurrence)
            .unwrap_or(0);

        let mut category_picker = CategoryPicker::new(categories);
        category_picker.input.text = schedule.category.clone();
        category_picker.update_filter();

        Self {
            id: Some(schedule.id.clone()),
            description: schedule.description.clone(),
            category: schedule.category.clone(),
            amount: format!("{:.2}", schedule.amount),
            currency: schedule.currency.clone(),
            recurrence: schedule.recurrence,
            next_date: schedule.next_date.clone(),
            field_focus: ScheduleField::Description,
            recurrence_picker_open: false,
            recurrence_index,
            category_picker,
            cursor_pos: 0,
        }
    }

    pub fn current_field_value(&self) -> &str {
        match self.field_focus {
            ScheduleField::Description => &self.description,
            ScheduleField::Category => &self.category_picker.input.text,
            ScheduleField::Amount => &self.amount,
            ScheduleField::NextDate => &self.next_date,
            ScheduleField::Recurrence => "",
        }
    }

    pub fn next_field(&mut self) {
        self.cursor_pos = match self.field_focus {
            ScheduleField::Description => self.category_picker.input.text.len(),
            ScheduleField::Category => self.amount.len(),
            ScheduleField::Amount => self.next_date.len(),
            ScheduleField::NextDate => 0,
            ScheduleField::Recurrence => self.description.len(),
        };
        self.field_focus = match self.field_focus {
            ScheduleField::Description => ScheduleField::Category,
            ScheduleField::Category => ScheduleField::Amount,
            ScheduleField::Amount => ScheduleField::NextDate,
            ScheduleField::NextDate => ScheduleField::Recurrence,
            ScheduleField::Recurrence => ScheduleField::Description,
        };
    }

    pub fn prev_field(&mut self) {
        self.cursor_pos = match self.field_focus {
            ScheduleField::Description => 0,
            ScheduleField::Category => self.description.len(),
            ScheduleField::Amount => self.category_picker.input.text.len(),
            ScheduleField::NextDate => self.amount.len(),
            ScheduleField::Recurrence => self.next_date.len(),
        };
        self.field_focus = match self.field_focus {
            ScheduleField::Description => ScheduleField::Recurrence,
            ScheduleField::Category => ScheduleField::Description,
            ScheduleField::Amount => ScheduleField::Category,
            ScheduleField::NextDate => ScheduleField::Amount,
            ScheduleField::Recurrence => ScheduleField::NextDate,
        };
    }

    pub fn to_scheduled_transaction(&self) -> Option<ScheduledTransaction> {
        let amount: Decimal = self.amount.parse().ok()?;
        let id = self.id.clone().unwrap_or_else(|| {
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            self.description.hash(&mut hasher);
            self.next_date.hash(&mut hasher);
            amount.to_string().hash(&mut hasher);
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0).hash(&mut hasher);
            format!("sched_{:016x}", hasher.finish())
        });

        Some(ScheduledTransaction {
            id,
            description: self.description.clone(),
            category: self.category.clone(),
            amount,
            currency: self.currency.clone(),
            recurrence: self.recurrence,
            next_date: self.next_date.clone(),
            created_at: chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        })
    }
}

pub struct TransactionMatcher {
    pub schedule_id: String,
    pub candidates: Vec<Transaction>,
    pub list_state: ListState,
}

pub enum ViewMode {
    Transactions,
    Budget,
    Schedule,
}

#[derive(PartialEq, Clone)]
pub enum Focus {
    Accounts,
    Transactions,
}

#[derive(Clone)]
pub enum AccountRow {
    AllAccounts,
    Budget,
    Schedule,
    Separator,
    Active(usize),
    ArchivedHeader,
    Archived(usize),
}

pub struct AccountPanel {
    pub active_accounts: Vec<Account>,
    pub archived_accounts: Vec<Account>,
    pub rows: Vec<AccountRow>,
    pub list_state: ListState,
}

impl AccountPanel {
    pub fn new(accounts: Vec<Account>, archived_names: Vec<String>, order: Vec<String>) -> Self {
        let archived_set: std::collections::HashSet<_> = archived_names.iter().collect();
        let mut active_accounts = Vec::new();
        let mut archived_accounts = Vec::new();

        for account in accounts {
            if archived_set.contains(&account.name) {
                archived_accounts.push(account);
            } else {
                active_accounts.push(account);
            }
        }

        if !order.is_empty() {
            let order_map: std::collections::HashMap<_, _> = order.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
            active_accounts.sort_by_key(|a| order_map.get(a.name.as_str()).copied().unwrap_or(usize::MAX));
            archived_accounts.sort_by_key(|a| order_map.get(a.name.as_str()).copied().unwrap_or(usize::MAX));
        }

        let mut panel = Self {
            active_accounts,
            archived_accounts,
            rows: Vec::new(),
            list_state: ListState::default(),
        };
        panel.rebuild_rows();
        panel.list_state.select(Some(0));
        panel
    }

    fn rebuild_rows(&mut self) {
        self.rows.clear();
        self.rows.push(AccountRow::AllAccounts);
        self.rows.push(AccountRow::Budget);
        self.rows.push(AccountRow::Schedule);
        self.rows.push(AccountRow::Separator);
        for i in 0..self.active_accounts.len() {
            self.rows.push(AccountRow::Active(i));
        }
        if !self.archived_accounts.is_empty() {
            self.rows.push(AccountRow::Separator);
            self.rows.push(AccountRow::ArchivedHeader);
            for i in 0..self.archived_accounts.len() {
                self.rows.push(AccountRow::Archived(i));
            }
        }
    }

    fn selected_row(&self) -> Option<&AccountRow> {
        self.list_state.selected().and_then(|i| self.rows.get(i))
    }

    fn is_selectable(&self, idx: usize) -> bool {
        matches!(
            self.rows.get(idx),
            Some(AccountRow::AllAccounts | AccountRow::Budget | AccountRow::Schedule | AccountRow::Active(_) | AccountRow::Archived(_))
        )
    }

    pub fn next(&mut self) {
        let current = self.list_state.selected().unwrap_or(0);
        for i in (current + 1)..self.rows.len() {
            if self.is_selectable(i) {
                self.list_state.select(Some(i));
                return;
            }
        }
    }

    pub fn previous(&mut self) {
        let current = self.list_state.selected().unwrap_or(0);
        for i in (0..current).rev() {
            if self.is_selectable(i) {
                self.list_state.select(Some(i));
                return;
            }
        }
    }

    pub fn selected_account(&self) -> Option<&str> {
        match self.selected_row() {
            Some(AccountRow::AllAccounts) => None,
            Some(AccountRow::Active(i)) => Some(&self.active_accounts[*i].name),
            Some(AccountRow::Archived(i)) => Some(&self.archived_accounts[*i].name),
            _ => None,
        }
    }

    pub fn is_budget_selected(&self) -> bool {
        matches!(self.selected_row(), Some(AccountRow::Budget))
    }

    pub fn is_schedule_selected(&self) -> bool {
        matches!(self.selected_row(), Some(AccountRow::Schedule))
    }

    pub fn toggle_archive(&mut self, db_path: &PathBuf) -> Result<()> {
        match self.selected_row().cloned() {
            Some(AccountRow::Active(i)) => {
                let account = self.active_accounts.remove(i);
                let conn = Connection::open(db_path)?;
                archive_account(&conn, &account.name)?;
                self.archived_accounts.push(account);
                self.archived_accounts.sort_by(|a, b| a.name.cmp(&b.name));
                self.rebuild_rows();
                self.list_state.select(Some(0));
            }
            Some(AccountRow::Archived(i)) => {
                let account = self.archived_accounts.remove(i);
                let conn = Connection::open(db_path)?;
                unarchive_account(&conn, &account.name)?;
                self.active_accounts.push(account);
                self.active_accounts.sort_by(|a, b| a.name.cmp(&b.name));
                self.rebuild_rows();
                self.list_state.select(Some(0));
            }
            _ => {}
        }
        Ok(())
    }

    pub fn move_down(&mut self, db_path: &PathBuf) -> Result<()> {
        match self.selected_row().cloned() {
            Some(AccountRow::Active(i)) if i + 1 < self.active_accounts.len() => {
                self.active_accounts.swap(i, i + 1);
                self.rebuild_rows();
                self.next();
                self.save_order(db_path)?;
            }
            Some(AccountRow::Archived(i)) if i + 1 < self.archived_accounts.len() => {
                self.archived_accounts.swap(i, i + 1);
                self.rebuild_rows();
                self.next();
                self.save_order(db_path)?;
            }
            _ => {}
        }
        Ok(())
    }

    pub fn move_up(&mut self, db_path: &PathBuf) -> Result<()> {
        match self.selected_row().cloned() {
            Some(AccountRow::Active(i)) if i > 0 => {
                self.active_accounts.swap(i, i - 1);
                self.rebuild_rows();
                self.previous();
                self.save_order(db_path)?;
            }
            Some(AccountRow::Archived(i)) if i > 0 => {
                self.archived_accounts.swap(i, i - 1);
                self.rebuild_rows();
                self.previous();
                self.save_order(db_path)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn save_order(&self, db_path: &PathBuf) -> Result<()> {
        let order: Vec<String> = self.active_accounts.iter()
            .chain(self.archived_accounts.iter())
            .map(|a| a.name.clone())
            .collect();
        let conn = Connection::open(db_path)?;
        save_account_order(&conn, &order)?;
        Ok(())
    }
}

pub struct App {
    all_transactions: Vec<Transaction>,
    filtered_transactions: Vec<usize>,
    state: TableState,
    scroll_state: ScrollbarState,
    mode: Mode,
    view_mode: ViewMode,
    budget_view: Option<BudgetView>,
    schedule_view: Option<ScheduleView>,
    archived_account_names: Vec<String>,
    category_order: Vec<String>,
    hidden_categories: Vec<String>,
    db_path: PathBuf,
    panel_open: bool,
    account_panel: AccountPanel,
    focus: Focus,
    category_panel_open: bool,
    category_panel_scroll: usize,
    left_panel_width: u16,
    right_panel_width: u16,
    drag_state: DragState,
}

impl App {
    pub fn new(transactions: Vec<Transaction>, accounts: Vec<Account>, archived: Vec<String>, account_order: Vec<String>, category_order: Vec<String>, hidden_categories: Vec<String>, schedules: Vec<ScheduledTransaction>, db_path: PathBuf) -> Self {
        let len = transactions.len();
        let filtered: Vec<usize> = (0..len).collect();
        let mut state = TableState::default();
        if !transactions.is_empty() {
            state.select(Some(0));
        }
        let archived_names = archived.clone();
        Self {
            all_transactions: transactions,
            filtered_transactions: filtered,
            state,
            scroll_state: ScrollbarState::new(len),
            mode: Mode::Normal,
            view_mode: ViewMode::Transactions,
            budget_view: None,
            schedule_view: Some(ScheduleView::new(schedules)),
            archived_account_names: archived_names,
            category_order,
            hidden_categories,
            db_path,
            panel_open: false,
            account_panel: AccountPanel::new(accounts, archived, account_order),
            focus: Focus::Transactions,
            category_panel_open: false,
            category_panel_scroll: 0,
            left_panel_width: DEFAULT_PANEL_WIDTH,
            right_panel_width: DEFAULT_CATEGORY_PANEL_WIDTH,
            drag_state: DragState::None,
        }
    }

    fn visible_transactions(&self) -> impl Iterator<Item = &Transaction> {
        self.filtered_transactions.iter().map(|&i| &self.all_transactions[i])
    }

    fn selected_transaction(&self) -> Option<&Transaction> {
        self.state.selected()
            .and_then(|i| self.filtered_transactions.get(i))
            .map(|&idx| &self.all_transactions[idx])
    }

    fn selected_transaction_mut(&mut self) -> Option<&mut Transaction> {
        self.state.selected()
            .and_then(|i| self.filtered_transactions.get(i).copied())
            .map(|idx| &mut self.all_transactions[idx])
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
            self.budget_view = Some(BudgetView::new(&self.all_transactions, &self.archived_account_names, self.category_order.clone(), allowances, self.hidden_categories.clone()));
        } else if self.account_panel.is_schedule_selected() {
            self.view_mode = ViewMode::Schedule;
            self.budget_view = None;
        } else {
            self.view_mode = ViewMode::Transactions;
            self.budget_view = None;

            let account_filter = self.account_panel.selected_account();
            self.filtered_transactions = self.all_transactions
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    match account_filter {
                        None => true,
                        Some(name) => t.account_name == name,
                    }
                })
                .map(|(i, _)| i)
                .collect();

            self.scroll_state = ScrollbarState::new(self.filtered_transactions.len());
            if self.filtered_transactions.is_empty() {
                self.state.select(None);
            } else {
                self.state.select(Some(0));
                self.scroll_state = self.scroll_state.position(0);
            }
        }
    }

    fn next(&mut self) {
        if self.filtered_transactions.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => (i + 1).min(self.filtered_transactions.len() - 1),
            None => 0,
        };
        self.state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn previous(&mut self) {
        if self.filtered_transactions.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn page_down(&mut self, page_size: usize) {
        if self.filtered_transactions.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => (i + page_size).min(self.filtered_transactions.len() - 1),
            None => 0,
        };
        self.state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn page_up(&mut self, page_size: usize) {
        if self.filtered_transactions.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => i.saturating_sub(page_size),
            None => 0,
        };
        self.state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn home(&mut self) {
        if !self.filtered_transactions.is_empty() {
            self.state.select(Some(0));
            self.scroll_state = self.scroll_state.position(0);
        }
    }

    fn end(&mut self) {
        if !self.filtered_transactions.is_empty() {
            let last = self.filtered_transactions.len() - 1;
            self.state.select(Some(last));
            self.scroll_state = self.scroll_state.position(last);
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

    fn open_category_picker(&mut self) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        let categories = load_categories(&conn)?;
        self.mode = Mode::CategoryEdit(CategoryPicker::new(categories));
        Ok(())
    }

    fn toggle_cleared(&mut self) -> Result<()> {
        if let Some(transaction) = self.selected_transaction() {
            if transaction.reconciled {
                return Ok(());
            }
            let new_cleared = !transaction.cleared;
            let conn = Connection::open(&self.db_path)?;
            set_transaction_cleared(&conn, &transaction.id, new_cleared)?;
        }
        if let Some(transaction) = self.selected_transaction_mut() {
            transaction.cleared = !transaction.cleared;
        }
        Ok(())
    }

    fn open_reconcile_account_picker(&mut self) {
        let accounts: Vec<String> = self.account_panel.active_accounts
            .iter()
            .map(|a| a.name.clone())
            .collect();
        self.mode = Mode::ReconcileAccountSelect(AccountPicker::new(accounts));
    }

    fn start_reconciliation(&mut self, account_name: String) -> Result<()> {
        let conn = Connection::open(&self.db_path)?;
        let cleared_balance = get_cleared_balance(&conn, &account_name)?;
        let reconciled_balance = get_reconciled_balance(&conn, &account_name)?;

        self.mode = Mode::Reconciling(ReconciliationState {
            account_name,
            input: String::new(),
            cleared_balance,
            reconciled_balance,
        });
        Ok(())
    }

    fn finish_reconciliation(&mut self) -> Result<()> {
        if let Mode::Reconciling(ref state) = self.mode {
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
        self.mode = Mode::Normal;
        Ok(())
    }

    fn apply_category(&mut self) -> Result<()> {
        if let Mode::CategoryEdit(ref picker) = self.mode {
            let new_category = picker.input_or_selected().to_string();
            if let Some(transaction) = self.selected_transaction() {
                let conn = Connection::open(&self.db_path)?;
                update_user_category(&conn, &transaction.id, &new_category)?;
            }
            if let Some(transaction) = self.selected_transaction_mut() {
                transaction.user_category = Some(new_category);
            }
        }
        self.mode = Mode::Normal;
        Ok(())
    }

    fn toggle_panel(&mut self) {
        self.panel_open = !self.panel_open;
        if self.panel_open {
            self.focus = Focus::Accounts;
        } else {
            self.focus = Focus::Transactions;
        }
    }

    fn map_event(&self, key: KeyEvent) -> Action {
        if key.code == KeyCode::Char('e') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::TogglePanel;
        }

        match &self.mode {
            Mode::Normal => self.map_normal_key(key),
            Mode::CategoryEdit(_) => self.map_category_edit_key(key),
            Mode::ReconcileAccountSelect(_) => self.map_account_select_key(key),
            Mode::HeaderEdit(_) => self.map_header_edit_key(key),
            Mode::AllowanceEdit(helper) => self.map_allowance_edit_key(key, helper),
            Mode::ScheduleEdit(editor) => self.map_schedule_edit_key(key, editor),
            Mode::ScheduleMatch(_) => self.map_schedule_match_key(key),
            Mode::Reconciling(_) => self.map_reconciling_key(key),
        }
    }

    fn map_normal_key(&self, key: KeyEvent) -> Action {
        match key.code {
            KeyCode::Char('q') => Action::Quit,
            KeyCode::Esc => Action::CloseModal,
            KeyCode::Tab | KeyCode::BackTab if self.panel_open => Action::SwitchFocus,

            KeyCode::Char('h') | KeyCode::Left => Action::NavigateLeft,
            KeyCode::Char('l') | KeyCode::Right => Action::NavigateRight,
            KeyCode::Char('j') | KeyCode::Down => Action::NavigateDown,
            KeyCode::Char('k') | KeyCode::Up => Action::NavigateUp,

            KeyCode::Char('J') => Action::MoveAccountDown,
            KeyCode::Char('K') => Action::MoveAccountUp,

            KeyCode::Enter if self.focus == Focus::Accounts => Action::SelectAccount,

            KeyCode::Char('a') if self.focus == Focus::Accounts => Action::ToggleArchive,

            KeyCode::Char('d') | KeyCode::PageDown if self.focus == Focus::Transactions => Action::PageDown,
            KeyCode::Char('u') | KeyCode::PageUp if self.focus == Focus::Transactions => Action::PageUp,
            KeyCode::Char('g') | KeyCode::Home if self.focus == Focus::Transactions => Action::Home,
            KeyCode::Char('G') | KeyCode::End if self.focus == Focus::Transactions => Action::End,

            KeyCode::Char('c') if self.focus == Focus::Transactions && matches!(self.view_mode, ViewMode::Transactions) => {
                Action::OpenCategoryPicker
            }
            KeyCode::Char(' ') if self.focus == Focus::Transactions && matches!(self.view_mode, ViewMode::Transactions) => {
                Action::ToggleCleared
            }
            KeyCode::Char('R') if matches!(self.view_mode, ViewMode::Transactions) => Action::OpenReconciliation,

            KeyCode::Char('n') if matches!(self.view_mode, ViewMode::Budget) => Action::AddHeader(String::new()),
            KeyCode::Char('x') if matches!(self.view_mode, ViewMode::Budget) => Action::DeleteHeader,
            KeyCode::Char('b') if matches!(self.view_mode, ViewMode::Budget) => Action::OpenAllowanceEditor,
            KeyCode::Char('H') if matches!(self.view_mode, ViewMode::Budget) => Action::ToggleHidden,
            KeyCode::Enter if matches!(self.view_mode, ViewMode::Budget) && self.focus != Focus::Accounts => {
                Action::ToggleCategoryPanel
            }

            KeyCode::Char('n') if matches!(self.view_mode, ViewMode::Schedule) => Action::OpenScheduleEditor,
            KeyCode::Char('e') if matches!(self.view_mode, ViewMode::Schedule) => Action::EditSchedule,
            KeyCode::Char('d') | KeyCode::Char('x') if matches!(self.view_mode, ViewMode::Schedule) && self.focus != Focus::Accounts => {
                Action::DeleteSchedule
            }
            KeyCode::Char('m') if matches!(self.view_mode, ViewMode::Schedule) && self.focus != Focus::Accounts => {
                Action::OpenMatcher
            }

            _ => Action::Noop,
        }
    }

    fn map_category_edit_key(&self, key: KeyEvent) -> Action {
        match key.code {
            KeyCode::Esc => Action::CloseModal,
            KeyCode::Enter => Action::ApplyCategory,
            KeyCode::Down | KeyCode::Tab => Action::NavigateDown,
            KeyCode::Up | KeyCode::BackTab => Action::NavigateUp,
            _ => Action::PickerHandleKey(key.code),
        }
    }

    fn map_account_select_key(&self, key: KeyEvent) -> Action {
        match key.code {
            KeyCode::Esc => Action::CloseModal,
            KeyCode::Enter => Action::ConfirmModal,
            KeyCode::Down | KeyCode::Tab => Action::NavigateDown,
            KeyCode::Up | KeyCode::BackTab => Action::NavigateUp,
            _ => Action::PickerHandleKey(key.code),
        }
    }

    fn map_header_edit_key(&self, key: KeyEvent) -> Action {
        match key.code {
            KeyCode::Esc => Action::CloseModal,
            KeyCode::Enter => Action::ConfirmModal,
            _ => Action::PickerHandleKey(key.code),
        }
    }

    fn map_allowance_edit_key(&self, key: KeyEvent, helper: &AllowanceHelper) -> Action {
        match key.code {
            KeyCode::Esc => Action::CloseModal,
            KeyCode::Down | KeyCode::Char('j') => Action::AllowanceNext,
            KeyCode::Up | KeyCode::Char('k') => Action::AllowancePrevious,
            KeyCode::Enter => Action::ConfirmModal,
            KeyCode::Backspace if helper.is_manual_selected() => Action::InputBackspace,
            KeyCode::Char(c) if c.is_ascii_digit() || c == '.' || c == '-' => Action::InputChar(c),
            _ => Action::Noop,
        }
    }

    fn map_schedule_edit_key(&self, key: KeyEvent, editor: &ScheduleEditor) -> Action {
        if editor.recurrence_picker_open {
            match key.code {
                KeyCode::Esc => Action::CloseRecurrencePicker,
                KeyCode::Down | KeyCode::Char('j') => Action::RecurrenceNext,
                KeyCode::Up | KeyCode::Char('k') => Action::RecurrencePrevious,
                KeyCode::Enter => Action::SelectRecurrence,
                _ => Action::Noop,
            }
        } else {
            match key.code {
                KeyCode::Esc => Action::CloseModal,
                KeyCode::Tab => Action::ScheduleNextField,
                KeyCode::BackTab => Action::SchedulePrevField,
                KeyCode::Enter if editor.field_focus == ScheduleField::Recurrence => Action::OpenRecurrencePicker,
                KeyCode::Enter if editor.field_focus == ScheduleField::Category => Action::ScheduleConfirmCategory,
                KeyCode::Enter => Action::ConfirmModal,
                KeyCode::Down if editor.field_focus == ScheduleField::Category => Action::ScheduleCategoryDown,
                KeyCode::Up if editor.field_focus == ScheduleField::Category => Action::ScheduleCategoryUp,
                KeyCode::Left => Action::InputLeft,
                KeyCode::Right => Action::InputRight,
                KeyCode::Backspace => Action::InputBackspace,
                KeyCode::Char(c) => Action::InputChar(c),
                _ => Action::Noop,
            }
        }
    }

    fn map_schedule_match_key(&self, key: KeyEvent) -> Action {
        match key.code {
            KeyCode::Esc => Action::CloseModal,
            KeyCode::Down | KeyCode::Char('j') => Action::MatcherDown,
            KeyCode::Up | KeyCode::Char('k') => Action::MatcherUp,
            KeyCode::Enter => Action::MatchTransaction,
            _ => Action::Noop,
        }
    }

    fn map_reconciling_key(&self, key: KeyEvent) -> Action {
        match key.code {
            KeyCode::Esc => Action::CloseModal,
            KeyCode::Enter => Action::FinishReconciliation,
            KeyCode::Backspace => Action::InputBackspace,
            KeyCode::Char(c) if c.is_ascii_digit() || c == '.' || c == '-' => Action::InputChar(c),
            _ => Action::Noop,
        }
    }

    fn update(&mut self, action: Action, page_size: usize) -> Result<bool> {
        match action {
            Action::Quit => return Ok(false),
            Action::Noop => {}

            Action::TogglePanel => self.toggle_panel(),

            Action::CloseModal => {
                match &self.mode {
                    Mode::Normal => {
                        if self.category_panel_open {
                            self.category_panel_open = false;
                        } else if self.panel_open {
                            self.panel_open = false;
                            self.focus = Focus::Transactions;
                        }
                    }
                    _ => self.mode = Mode::Normal,
                }
            }

            Action::SwitchFocus => {
                self.focus = match self.focus {
                    Focus::Accounts => Focus::Transactions,
                    Focus::Transactions => Focus::Accounts,
                };
            }

            Action::NavigateLeft => {
                match self.view_mode {
                    ViewMode::Budget => {
                        if self.focus == Focus::Transactions && self.panel_open {
                            self.focus = Focus::Accounts;
                        } else {
                            if let Some(ref mut budget) = self.budget_view {
                                budget.previous_month(&self.all_transactions, &self.archived_account_names);
                            }
                            self.reload_budget_allowances();
                            self.category_panel_scroll = 0;
                        }
                    }
                    ViewMode::Schedule | ViewMode::Transactions => {
                        if self.panel_open && self.focus == Focus::Transactions {
                            self.focus = Focus::Accounts;
                        }
                    }
                }
            }

            Action::NavigateRight => {
                match self.view_mode {
                    ViewMode::Budget => {
                        if self.focus == Focus::Accounts {
                            self.focus = Focus::Transactions;
                        } else {
                            if let Some(ref mut budget) = self.budget_view {
                                budget.next_month(&self.all_transactions, &self.archived_account_names);
                            }
                            self.reload_budget_allowances();
                            self.category_panel_scroll = 0;
                        }
                    }
                    ViewMode::Schedule | ViewMode::Transactions => {
                        if self.panel_open && self.focus == Focus::Accounts {
                            self.focus = Focus::Transactions;
                        }
                    }
                }
            }

            Action::NavigateDown => {
                match &mut self.mode {
                    Mode::Normal => {
                        if matches!(self.view_mode, ViewMode::Budget) {
                            if self.focus == Focus::Accounts {
                                self.account_panel.next();
                                self.update_filter();
                            } else if let Some(ref mut budget) = self.budget_view {
                                budget.next();
                            }
                            self.category_panel_scroll = 0;
                        } else if matches!(self.view_mode, ViewMode::Schedule) {
                            if self.focus == Focus::Accounts {
                                self.account_panel.next();
                                self.update_filter();
                            } else if let Some(ref mut schedule) = self.schedule_view {
                                schedule.next();
                            }
                        } else {
                            match self.focus {
                                Focus::Accounts => {
                                    self.account_panel.next();
                                    self.update_filter();
                                }
                                Focus::Transactions => self.next(),
                            }
                        }
                    }
                    Mode::CategoryEdit(picker) => picker.next(),
                    Mode::ReconcileAccountSelect(picker) => picker.next(),
                    _ => {}
                }
            }

            Action::NavigateUp => {
                match &mut self.mode {
                    Mode::Normal => {
                        if matches!(self.view_mode, ViewMode::Budget) {
                            if self.focus == Focus::Accounts {
                                self.account_panel.previous();
                                self.update_filter();
                            } else if let Some(ref mut budget) = self.budget_view {
                                budget.previous();
                            }
                            self.category_panel_scroll = 0;
                        } else if matches!(self.view_mode, ViewMode::Schedule) {
                            if self.focus == Focus::Accounts {
                                self.account_panel.previous();
                                self.update_filter();
                            } else if let Some(ref mut schedule) = self.schedule_view {
                                schedule.previous();
                            }
                        } else {
                            match self.focus {
                                Focus::Accounts => {
                                    self.account_panel.previous();
                                    self.update_filter();
                                }
                                Focus::Transactions => self.previous(),
                            }
                        }
                    }
                    Mode::CategoryEdit(picker) => picker.previous(),
                    Mode::ReconcileAccountSelect(picker) => picker.previous(),
                    _ => {}
                }
            }

            Action::MoveAccountDown => {
                if matches!(self.view_mode, ViewMode::Budget) {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.move_down(&self.all_transactions, &self.archived_account_names);
                        self.category_order = budget.category_order.clone();
                        self.save_category_order()?;
                    }
                } else if self.focus == Focus::Accounts {
                    self.account_panel.move_down(&self.db_path)?;
                    self.update_filter();
                }
            }

            Action::MoveAccountUp => {
                if matches!(self.view_mode, ViewMode::Budget) {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.move_up(&self.all_transactions, &self.archived_account_names);
                        self.category_order = budget.category_order.clone();
                        self.save_category_order()?;
                    }
                } else if self.focus == Focus::Accounts {
                    self.account_panel.move_up(&self.db_path)?;
                    self.update_filter();
                }
            }

            Action::SelectAccount => {
                self.focus = Focus::Transactions;
            }

            Action::ToggleArchive => {
                self.account_panel.toggle_archive(&self.db_path)?;
            }

            Action::PageDown => self.page_down(page_size / 2),
            Action::PageUp => self.page_up(page_size / 2),
            Action::Home => self.home(),
            Action::End => self.end(),

            Action::OpenCategoryPicker => self.open_category_picker()?,
            Action::ToggleCleared => self.toggle_cleared()?,
            Action::ApplyCategory => self.apply_category()?,
            Action::OpenReconciliation => self.open_reconcile_account_picker(),

            Action::ConfirmModal => {
                match &mut self.mode {
                    Mode::ReconcileAccountSelect(picker) => {
                        if let Some(account) = picker.selected() {
                            let account_name = account.to_string();
                            self.start_reconciliation(account_name)?;
                        }
                    }
                    Mode::HeaderEdit(input) => {
                        if !input.text.is_empty() {
                            let name = input.text.clone();
                            if let Some(ref mut budget) = self.budget_view {
                                budget.add_header(name, &self.all_transactions, &self.archived_account_names);
                                self.category_order = budget.category_order.clone();
                                self.save_category_order()?;
                            }
                        }
                        self.mode = Mode::Normal;
                    }
                    Mode::AllowanceEdit(helper) => {
                        if let Some(amount) = helper.selected_value() {
                            if let Some(ref mut budget) = self.budget_view {
                                let category = helper.category.clone();
                                let month = budget.selected_month().to_string();
                                budget.set_allowance(&category, amount);
                                if let Ok(conn) = Connection::open(&self.db_path) {
                                    let _ = save_budget_allowance(&conn, &category, &month, amount);
                                }
                            }
                        }
                        self.mode = Mode::Normal;
                    }
                    Mode::ScheduleEdit(editor) => {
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
                        self.mode = Mode::Normal;
                    }
                    _ => {}
                }
            }

            Action::AddHeader(_) => {
                self.mode = Mode::HeaderEdit(TextInput::new());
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
                        let helper = AllowanceHelper::new(
                            category.to_string(),
                            stats.avg_12_months,
                            stats.avg_6_months,
                            stats.avg_3_months,
                            last_month_allowance,
                        );
                        self.mode = Mode::AllowanceEdit(helper);
                    }
                }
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
                if let Some(ref budget) = self.budget_view {
                    if budget.selected_category().is_some() {
                        self.category_panel_open = !self.category_panel_open;
                        self.category_panel_scroll = 0;
                    }
                }
            }

            Action::OpenScheduleEditor => {
                let categories = Connection::open(&self.db_path)
                    .ok()
                    .and_then(|conn| load_categories(&conn).ok())
                    .unwrap_or_default();
                self.mode = Mode::ScheduleEdit(ScheduleEditor::new(categories));
            }

            Action::EditSchedule => {
                if let Some(ref schedule_view) = self.schedule_view {
                    if let Some(schedule) = schedule_view.selected() {
                        let categories = Connection::open(&self.db_path)
                            .ok()
                            .and_then(|conn| load_categories(&conn).ok())
                            .unwrap_or_default();
                        self.mode = Mode::ScheduleEdit(ScheduleEditor::from_schedule(schedule, categories));
                    }
                }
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

            Action::OpenMatcher => {
                if let Some(ref schedule_view) = self.schedule_view {
                    if let Some(schedule) = schedule_view.selected() {
                        if let Ok(conn) = Connection::open(&self.db_path) {
                            if let Ok(candidates) = get_candidate_transactions(&conn, schedule) {
                                let mut matcher = TransactionMatcher {
                                    schedule_id: schedule.id.clone(),
                                    candidates,
                                    list_state: ListState::default(),
                                };
                                if !matcher.candidates.is_empty() {
                                    matcher.list_state.select(Some(0));
                                }
                                self.mode = Mode::ScheduleMatch(matcher);
                            }
                        }
                    }
                }
            }

            Action::MatchTransaction => {
                if let Mode::ScheduleMatch(ref matcher) = self.mode {
                    if let Some(selected) = matcher.list_state.selected() {
                        if let Some(transaction) = matcher.candidates.get(selected) {
                            let schedule_id = matcher.schedule_id.clone();
                            let transaction_id = transaction.id.clone();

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
                        }
                    }
                }
                self.mode = Mode::Normal;
            }

            Action::FinishReconciliation => {
                if let Mode::Reconciling(ref state) = self.mode {
                    if let Ok(statement_balance) = state.input.parse::<Decimal>() {
                        let expected = state.reconciled_balance + state.cleared_balance;
                        let diff = (statement_balance - expected).abs();
                        if diff < Decimal::new(1, 2) {
                            self.finish_reconciliation()?;
                        }
                    }
                }
            }

            Action::PickerHandleKey(key_code) => {
                match &mut self.mode {
                    Mode::CategoryEdit(picker) => { picker.handle_key(key_code); }
                    Mode::ReconcileAccountSelect(picker) => { picker.handle_key(key_code); }
                    Mode::HeaderEdit(input) => { input.handle_key(key_code); }
                    _ => {}
                }
            }

            Action::AllowanceNext => {
                if let Mode::AllowanceEdit(helper) = &mut self.mode {
                    helper.next();
                }
            }

            Action::AllowancePrevious => {
                if let Mode::AllowanceEdit(helper) = &mut self.mode {
                    helper.previous();
                }
            }

            Action::InputChar(c) => {
                match &mut self.mode {
                    Mode::AllowanceEdit(helper) => {
                        helper.selected = helper.options.len() - 1;
                        helper.manual_input.push(c);
                    }
                    Mode::Reconciling(state) => {
                        state.input.push(c);
                    }
                    Mode::ScheduleEdit(editor) => {
                        let pos = editor.cursor_pos;
                        match editor.field_focus {
                            ScheduleField::Description => {
                                editor.description.insert(pos, c);
                                editor.cursor_pos += 1;
                            }
                            ScheduleField::Category => {
                                editor.category_picker.input.text.insert(pos, c);
                                editor.category_picker.update_filter();
                                editor.category = editor.category_picker.input_or_selected().to_string();
                                editor.cursor_pos += 1;
                            }
                            ScheduleField::Amount if c.is_ascii_digit() || c == '.' || c == '-' => {
                                editor.amount.insert(pos, c);
                                editor.cursor_pos += 1;
                            }
                            ScheduleField::NextDate if c.is_ascii_digit() || c == '-' => {
                                editor.next_date.insert(pos, c);
                                editor.cursor_pos += 1;
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }

            Action::InputBackspace => {
                match &mut self.mode {
                    Mode::AllowanceEdit(helper) => {
                        helper.manual_input.pop();
                    }
                    Mode::Reconciling(state) => {
                        state.input.pop();
                    }
                    Mode::ScheduleEdit(editor) => {
                        if editor.cursor_pos > 0 {
                            let pos = editor.cursor_pos - 1;
                            match editor.field_focus {
                                ScheduleField::Description => { editor.description.remove(pos); }
                                ScheduleField::Category => {
                                    editor.category_picker.input.text.remove(pos);
                                    editor.category_picker.update_filter();
                                    editor.category = editor.category_picker.input_or_selected().to_string();
                                }
                                ScheduleField::Amount => { editor.amount.remove(pos); }
                                ScheduleField::NextDate => { editor.next_date.remove(pos); }
                                ScheduleField::Recurrence => {}
                            }
                            editor.cursor_pos -= 1;
                        }
                    }
                    _ => {}
                }
            }

            Action::InputLeft => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    if editor.cursor_pos > 0 {
                        editor.cursor_pos -= 1;
                    }
                }
            }

            Action::InputRight => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    let len = editor.current_field_value().len();
                    if editor.cursor_pos < len {
                        editor.cursor_pos += 1;
                    }
                }
            }

            Action::ScheduleNextField => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    editor.next_field();
                }
            }

            Action::SchedulePrevField => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    editor.prev_field();
                }
            }

            Action::OpenRecurrencePicker => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    editor.recurrence_picker_open = true;
                }
            }

            Action::CloseRecurrencePicker => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    editor.recurrence_picker_open = false;
                }
            }

            Action::RecurrenceNext => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    let options = Recurrence::all_options();
                    editor.recurrence_index = (editor.recurrence_index + 1).min(options.len() - 1);
                }
            }

            Action::RecurrencePrevious => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    editor.recurrence_index = editor.recurrence_index.saturating_sub(1);
                }
            }

            Action::SelectRecurrence => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    let options = Recurrence::all_options();
                    if let Some(recurrence) = options.get(editor.recurrence_index) {
                        editor.recurrence = *recurrence;
                    }
                    editor.recurrence_picker_open = false;
                }
            }

            Action::ScheduleCategoryUp => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    editor.category_picker.previous();
                    editor.category = editor.category_picker.input_or_selected().to_string();
                }
            }

            Action::ScheduleCategoryDown => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    editor.category_picker.next();
                    editor.category = editor.category_picker.input_or_selected().to_string();
                }
            }

            Action::ScheduleConfirmCategory => {
                if let Mode::ScheduleEdit(editor) = &mut self.mode {
                    editor.category = editor.category_picker.input_or_selected().to_string();
                    editor.next_field();
                }
            }

            Action::MatcherUp => {
                if let Mode::ScheduleMatch(matcher) = &mut self.mode {
                    let current = matcher.list_state.selected().unwrap_or(0);
                    matcher.list_state.select(Some(current.saturating_sub(1)));
                }
            }

            Action::MatcherDown => {
                if let Mode::ScheduleMatch(matcher) = &mut self.mode {
                    let current = matcher.list_state.selected().unwrap_or(0);
                    let next = (current + 1).min(matcher.candidates.len().saturating_sub(1));
                    matcher.list_state.select(Some(next));
                }
            }
        }
        Ok(true)
    }

    pub fn run(mut self, mut terminal: DefaultTerminal) -> Result<()> {
        loop {
            terminal.draw(|frame| self.draw(frame))?;

            let term_size = terminal.size()?;
            let page_size = term_size.height.saturating_sub(6) as usize;

            match event::read()? {
                Event::Mouse(mouse) => {
                    self.handle_mouse(mouse, term_size.width);
                }
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    let action = self.map_event(key);
                    if !self.update(action, page_size)? {
                        break;
                    }
                }
                _ => {}
            }
        }
        Ok(())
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
                        let new_width = mouse.column.max(MIN_PANEL_WIDTH).min(MAX_PANEL_WIDTH);
                        self.left_panel_width = new_width;
                    }
                    DragState::RightPanel => {
                        let new_width = term_width.saturating_sub(mouse.column).max(MIN_PANEL_WIDTH).min(MAX_PANEL_WIDTH);
                        self.right_panel_width = new_width;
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

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let main_layout = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).split(area);

        match self.view_mode {
            ViewMode::Transactions => {
                if self.panel_open {
                    let h_layout = Layout::horizontal([Constraint::Length(self.left_panel_width), Constraint::Min(0)])
                        .split(main_layout[0]);
                    self.render_account_panel(frame, h_layout[0]);
                    self.render_table(frame, h_layout[1]);
                } else {
                    self.render_table(frame, main_layout[0]);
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
                        self.render_category_panel(frame, h_layout[2]);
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
                        self.render_category_panel(frame, h_layout[1]);
                    }
                    (false, false) => {
                        self.render_budget(frame, main_layout[0]);
                    }
                }
            }
            ViewMode::Schedule => {
                if self.panel_open {
                    let h_layout = Layout::horizontal([Constraint::Length(self.left_panel_width), Constraint::Min(0)])
                        .split(main_layout[0]);
                    self.render_account_panel(frame, h_layout[0]);
                    self.render_schedule(frame, h_layout[1]);
                } else {
                    self.render_schedule(frame, main_layout[0]);
                }
            }
        }

        self.render_footer(frame, main_layout[1]);

        if matches!(self.mode, Mode::CategoryEdit(_)) {
            self.render_category_popup(frame, area);
        }

        if matches!(self.mode, Mode::ReconcileAccountSelect(_)) {
            self.render_account_picker_popup(frame, area);
        }

        if let Mode::HeaderEdit(ref input) = self.mode {
            self.render_header_popup(frame, area, input);
        }

        if let Mode::AllowanceEdit(ref helper) = self.mode {
            self.render_allowance_popup(frame, area, helper);
        }

        if matches!(self.mode, Mode::ScheduleEdit(_)) {
            self.render_schedule_popup(frame, area);
        }

        if matches!(self.mode, Mode::ScheduleMatch(_)) {
            self.render_match_popup(frame, area);
        }

        if let Mode::Reconciling(ref state) = self.mode {
            self.render_reconciliation_popup(frame, area, state);
        }
    }

    fn render_header_popup(&self, frame: &mut Frame, area: Rect, input: &TextInput) {
        let popup_width = 40.min(area.width.saturating_sub(4));
        let popup_height = 5;

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" New Header ")
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let input_text = Paragraph::new(format!("= {} =", input.text))
            .style(Style::new().bold().fg(Color::Yellow));
        frame.render_widget(input_text, Rect { y: inner.y + 1, height: 1, ..inner });

        let cursor_x = inner.x + 2 + input.cursor_pos as u16;
        let cursor_y = inner.y + 1;
        frame.set_cursor_position((cursor_x, cursor_y));
    }

    fn render_allowance_popup(&self, frame: &mut Frame, area: Rect, helper: &AllowanceHelper) {
        let popup_width = 36.min(area.width.saturating_sub(4));
        let popup_height = (helper.options.len() as u16 + 3).min(area.height.saturating_sub(4));

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let display_name = if helper.category.is_empty() {
            "Uncategorized"
        } else {
            &helper.category
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(format!(" {} ", truncate(display_name, 24)))
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        for (i, opt) in helper.options.iter().enumerate() {
            let is_selected = i == helper.selected;
            let prefix = if is_selected { "▶ " } else { "  " };

            let line = match opt {
                AllowanceOption::Manual => {
                    let input_display = if helper.manual_input.is_empty() {
                        "".to_string()
                    } else {
                        helper.manual_input.clone()
                    };
                    format!("{}{:<12} {}", prefix, opt.label(), input_display)
                }
                _ => {
                    format!("{}{:<12} {:>10.2}", prefix, opt.label(), opt.value().unwrap_or(Decimal::ZERO))
                }
            };

            let style = if is_selected {
                Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };

            let y = inner.y + i as u16;
            if y < inner.y + inner.height {
                frame.render_widget(
                    Paragraph::new(line).style(style),
                    Rect { x: inner.x, y, width: inner.width, height: 1 },
                );

                if is_selected && matches!(opt, AllowanceOption::Manual) {
                    let cursor_x = inner.x + 2 + 12 + 1 + helper.manual_input.len() as u16;
                    frame.set_cursor_position((cursor_x, y));
                }
            }
        }
    }

    fn render_reconciliation_popup(&self, frame: &mut Frame, area: Rect, state: &ReconciliationState) {
        let popup_width = 50.min(area.width.saturating_sub(4));
        let popup_height = 12;

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(format!(" Reconcile: {} ", truncate(&state.account_name, 25)))
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let expected_balance = state.reconciled_balance + state.cleared_balance;
        let statement_balance: Decimal = state.input.parse().unwrap_or(Decimal::ZERO);
        let difference = statement_balance - expected_balance;

        let diff_style = if difference.abs() < Decimal::new(1, 2) {
            Style::new().fg(Color::Green)
        } else {
            Style::new().fg(Color::Red)
        };

        let lines = vec![
            Line::from(vec![
                ratatui::text::Span::raw(" Reconciled balance:  "),
                ratatui::text::Span::styled(format!("{:>12.2}", state.reconciled_balance), Style::new().fg(Color::DarkGray)),
            ]),
            Line::from(vec![
                ratatui::text::Span::raw(" + Cleared balance:   "),
                ratatui::text::Span::styled(format!("{:>12.2}", state.cleared_balance), Style::new().fg(Color::Green)),
            ]),
            Line::from(vec![
                ratatui::text::Span::raw(" = Expected balance:  "),
                ratatui::text::Span::styled(format!("{:>12.2}", expected_balance), Style::new().bold()),
            ]),
            Line::from(""),
            Line::from(vec![
                ratatui::text::Span::raw(" Statement balance:   "),
                ratatui::text::Span::styled(format!("{:>12}", if state.input.is_empty() { "_".to_string() } else { state.input.clone() }), Style::new().bold().fg(Color::Yellow)),
            ]),
            Line::from(""),
            Line::from(vec![
                ratatui::text::Span::raw(" Difference:          "),
                ratatui::text::Span::styled(format!("{:>12.2}", difference), diff_style),
            ]),
            Line::from(""),
            if difference.abs() < Decimal::new(1, 2) {
                Line::from(ratatui::text::Span::styled(" Press Enter to reconcile", Style::new().fg(Color::Green)))
            } else {
                Line::from(ratatui::text::Span::styled(" Balances must match to reconcile", Style::new().fg(Color::DarkGray)))
            },
        ];

        let text = Paragraph::new(lines);
        frame.render_widget(text, inner);
    }

    fn render_account_panel(&mut self, frame: &mut Frame, area: Rect) {
        let border_style = if self.focus == Focus::Accounts {
            Style::new().fg(Color::Cyan)
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(" Accounts ")
            .title_style(Style::new().bold());

        let inner_width = area.width.saturating_sub(4) as usize;
        let separator_line: String = "─".repeat(inner_width);

        let items: Vec<ListItem> = self.account_panel.rows.iter().map(|row| {
            match row {
                AccountRow::AllAccounts => {
                    ListItem::new(Line::from("  All Accounts"))
                }
                AccountRow::Budget => {
                    ListItem::new(Line::from("  Budget"))
                }
                AccountRow::Schedule => {
                    ListItem::new(Line::from("  Schedule"))
                }
                AccountRow::Separator => {
                    ListItem::new(Line::from(format!("  {}", separator_line)))
                        .style(Style::new().fg(Color::DarkGray))
                }
                AccountRow::Active(i) => {
                    let account = &self.account_panel.active_accounts[*i];
                    let balance_str = format!("{:>10.2} {}", account.balance, account.currency);
                    let name_width = inner_width.saturating_sub(balance_str.len()).saturating_sub(3);
                    let line = format!("  {:<width$} {}",
                        truncate(&account.name, name_width),
                        balance_str,
                        width = name_width
                    );
                    ListItem::new(Line::from(line))
                }
                AccountRow::ArchivedHeader => {
                    ListItem::new(Line::from("  Archived"))
                        .style(Style::new().fg(Color::DarkGray).add_modifier(Modifier::ITALIC))
                }
                AccountRow::Archived(i) => {
                    let account = &self.account_panel.archived_accounts[*i];
                    let balance_str = format!("{:>10.2} {}", account.balance, account.currency);
                    let name_width = inner_width.saturating_sub(balance_str.len()).saturating_sub(3);
                    let line = format!("  {:<width$} {}",
                        truncate(&account.name, name_width),
                        balance_str,
                        width = name_width
                    );
                    ListItem::new(Line::from(line)).style(Style::new().fg(Color::DarkGray))
                }
            }
        }).collect();

        let list = List::new(items)
            .block(block)
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, area, &mut self.account_panel.list_state);
    }

    fn render_table(&mut self, frame: &mut Frame, area: Rect) {
        let border_style = if self.focus == Focus::Transactions {
            Style::new()
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let header = Row::new(vec![
            Cell::from(""),
            Cell::from("Date"),
            Cell::from("Payee"),
            Cell::from("Category"),
            Cell::from("Amount"),
            Cell::from("Balance"),
            Cell::from("Account"),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let rows: Vec<_> = self.visible_transactions().map(|t| {
            let amount_style = if t.is_expense() {
                Style::new().fg(Color::Red)
            } else {
                Style::new().fg(Color::Green)
            };

            let status_cell = match t.status_icon() {
                "🔒" => Cell::from("🔒").style(Style::new().fg(Color::DarkGray)),
                "✓" => Cell::from("✓").style(Style::new().fg(Color::Green)),
                _ => Cell::from(" "),
            };

            Row::new(vec![
                status_cell,
                Cell::from(t.display_date().to_string()),
                Cell::from(truncate(&t.description, 40)),
                Cell::from(truncate(t.display_category(), 20)),
                Cell::from(format!("{:>10.2} {}", t.amount, t.currency)).style(amount_style),
                Cell::from(format!("{:>12.2}", t.balance)),
                Cell::from(truncate(&t.account_name, 20)),
            ])
        }).collect();

        let widths = [
            Constraint::Length(2),
            Constraint::Length(12),
            Constraint::Min(20),
            Constraint::Length(22),
            Constraint::Length(18),
            Constraint::Length(14),
            Constraint::Length(22),
        ];

        let title = match self.account_panel.selected_account() {
            Some(name) => format!(" {} ({}) ", name, self.filtered_transactions.len()),
            None => format!(" Transactions ({}) ", self.filtered_transactions.len()),
        };

        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(border_style)
                    .title(title)
                    .title_style(Style::new().bold()),
            );

        frame.render_stateful_widget(table, area, &mut self.state);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: area.right().saturating_sub(1),
            y: area.y + 1,
            width: 1,
            height: area.height.saturating_sub(2),
        };

        frame.render_stateful_widget(scrollbar, scrollbar_area, &mut self.scroll_state);
    }

    fn render_budget(&mut self, frame: &mut Frame, area: Rect) {
        let Some(ref mut budget) = self.budget_view else { return };

        let border_style = if self.focus == Focus::Transactions {
            Style::new()
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let layout = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(0),
        ]).split(area);

        let available_width = layout[0].width.saturating_sub(2).saturating_sub(10) as usize;
        let month_width = MONTH_TAB_WIDTH;
        let max_visible_months = available_width / month_width;

        let total_months = budget.months.len();
        budget.ensure_month_visible(max_visible_months);

        let start_idx = budget.month_scroll_offset;
        let end_idx = (start_idx + max_visible_months).min(total_months);

        let show_left_arrow = start_idx > 0;
        let show_right_arrow = end_idx < total_months;

        let selected_month = budget.selected_month();
        let mut spans = Vec::new();
        if show_left_arrow {
            spans.push(ratatui::text::Span::styled(" ← ", Style::new().fg(Color::Yellow)));
        } else {
            spans.push(ratatui::text::Span::raw("   "));
        }

        for month in budget.months.iter().skip(start_idx).take(end_idx - start_idx) {
            if month == selected_month {
                spans.push(ratatui::text::Span::styled(
                    format!(" {} ", month),
                    Style::new().fg(Color::Cyan).add_modifier(Modifier::REVERSED)
                ));
            } else {
                spans.push(ratatui::text::Span::styled(
                    format!(" {} ", month),
                    Style::new().fg(Color::DarkGray)
                ));
            }
        }

        if show_right_arrow {
            spans.push(ratatui::text::Span::styled(" → ", Style::new().fg(Color::Yellow)));
        }

        let tabs_text = Text::from(Line::from(spans));
        let tabs = Paragraph::new(tabs_text)
            .block(Block::default().borders(Borders::ALL).border_style(border_style).title(" Budget ").title_style(Style::new().bold()));
        frame.render_widget(tabs, layout[0]);

        let header = Row::new(vec![
            Cell::from("Category"),
            Cell::from("Income"),
            Cell::from("Spending"),
            Cell::from("Net"),
            Cell::from("Allowance"),
            Cell::from("Remaining"),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let rows = budget.items.iter().map(|item| {
            match item {
                crate::budget::BudgetItem::Header(name) => {
                    Row::new(vec![
                        Cell::from(format!("= {} =", name)).style(Style::new().bold().fg(Color::Yellow)),
                        Cell::from(""),
                        Cell::from(""),
                        Cell::from(""),
                        Cell::from(""),
                        Cell::from(""),
                    ])
                }
                crate::budget::BudgetItem::Category(cs) => {
                    let net = cs.income - cs.spending;
                    let net_style = if net < Decimal::ZERO {
                        Style::new().fg(Color::Red)
                    } else {
                        Style::new().fg(Color::Green)
                    };

                    let allowance_text = cs.allowance
                        .map(|a| format!("{:>10.2}", a))
                        .unwrap_or_else(|| "         -".to_string());

                    let remaining_cell = if let Some(allowance) = cs.allowance {
                        let remaining = allowance - cs.spending;
                        let style = if remaining < Decimal::ZERO {
                            Style::new().fg(Color::Red)
                        } else {
                            Style::new().fg(Color::Green)
                        };
                        Cell::from(format!("{:>10.2}", remaining)).style(style)
                    } else {
                        Cell::from("         -")
                    };

                    let (category_name, category_style) = if cs.category.is_empty() {
                        ("Uncategorized", Style::new().fg(Color::Red))
                    } else {
                        (cs.category.as_str(), Style::new())
                    };

                    Row::new(vec![
                        Cell::from(format!("  {}", truncate(category_name, 28))).style(category_style),
                        Cell::from(format!("{:>10.2}", cs.income)).style(Style::new().fg(Color::Green)),
                        Cell::from(format!("{:>10.2}", cs.spending)).style(Style::new().fg(Color::Red)),
                        Cell::from(format!("{:>10.2}", net)).style(net_style),
                        Cell::from(allowance_text),
                        remaining_cell,
                    ])
                }
            }
        });

        let widths = [
            Constraint::Min(20),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
            Constraint::Length(AMOUNT_COLUMN_WIDTH),
        ];

        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .block(Block::default().borders(Borders::ALL).border_style(border_style));

        frame.render_stateful_widget(table, layout[1], &mut budget.table_state);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: layout[1].right().saturating_sub(1),
            y: layout[1].y + 1,
            width: 1,
            height: layout[1].height.saturating_sub(2),
        };

        frame.render_stateful_widget(scrollbar, scrollbar_area, &mut budget.scroll_state);
    }

    fn render_schedule(&mut self, frame: &mut Frame, area: Rect) {
        let Some(ref mut schedule) = self.schedule_view else { return };

        let border_style = if self.focus == Focus::Transactions {
            Style::new()
        } else {
            Style::new().fg(Color::DarkGray)
        };

        let today = chrono::Local::now().format("%Y-%m-%d").to_string();

        let header = Row::new(vec![
            Cell::from("Next Date"),
            Cell::from("Description"),
            Cell::from("Category"),
            Cell::from("Amount"),
            Cell::from("Recurrence"),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let rows = schedule.schedules.iter().map(|s| {
            let is_overdue = s.next_date < today;
            let date_style = if is_overdue {
                Style::new().fg(Color::Red)
            } else {
                Style::new()
            };

            let amount_style = if s.amount < Decimal::ZERO {
                Style::new().fg(Color::Red)
            } else {
                Style::new().fg(Color::Green)
            };

            Row::new(vec![
                Cell::from(s.next_date.clone()).style(date_style),
                Cell::from(truncate(&s.description, 30)),
                Cell::from(truncate(&s.category, 20)),
                Cell::from(format!("{:>10.2} {}", s.amount, s.currency)).style(amount_style),
                Cell::from(s.recurrence.display()),
            ])
        });

        let widths = [
            Constraint::Length(12),
            Constraint::Min(20),
            Constraint::Length(22),
            Constraint::Length(18),
            Constraint::Length(18),
        ];

        let count = schedule.schedules.len();
        let title = format!(" Schedule ({}) ", count);

        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(border_style)
                    .title(title)
                    .title_style(Style::new().bold()),
            );

        frame.render_stateful_widget(table, area, &mut schedule.table_state);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: area.right().saturating_sub(1),
            y: area.y + 1,
            width: 1,
            height: area.height.saturating_sub(2),
        };

        frame.render_stateful_widget(scrollbar, scrollbar_area, &mut schedule.scroll_state);
    }

    fn render_category_panel(&self, frame: &mut Frame, area: Rect) {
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
                    ratatui::text::Span::styled(
                        format!("{:>8.2} ", t.amount),
                        amount_style
                    ),
                    ratatui::text::Span::raw(truncate(&t.description, 20)),
                ]);
                ListItem::new(line)
            })
            .collect();

        let tx_list = List::new(tx_items);
        frame.render_widget(tx_list, tx_inner);
    }

    fn render_category_popup(&mut self, frame: &mut Frame, area: Rect) {
        let Mode::CategoryEdit(picker) = &mut self.mode else { return };

        let popup_width = 50.min(area.width.saturating_sub(4));
        let popup_height = 15.min(area.height.saturating_sub(4));

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Set Category ")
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
            .map(|cat| ListItem::new(Line::from(cat.as_str())))
            .collect();

        let list = List::new(items)
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, layout[1], &mut picker.list_state);
    }

    fn render_account_picker_popup(&mut self, frame: &mut Frame, area: Rect) {
        let Mode::ReconcileAccountSelect(picker) = &mut self.mode else { return };

        let popup_width = 50.min(area.width.saturating_sub(4));
        let popup_height = 15.min(area.height.saturating_sub(4));

        let popup_area = Rect {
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

    fn render_schedule_popup(&self, frame: &mut Frame, area: Rect) {
        let Mode::ScheduleEdit(editor) = &self.mode else { return };

        let popup_width = 60.min(area.width.saturating_sub(4));
        let popup_height = 24.min(area.height.saturating_sub(4));

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let title = if editor.id.is_some() { " Edit Schedule " } else { " New Schedule " };
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(title)
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let field_layout = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(1),
        ]).split(inner);

        let fields = [
            ("Description", &editor.description, ScheduleField::Description),
            ("Category", &editor.category, ScheduleField::Category),
            ("Amount", &editor.amount, ScheduleField::Amount),
            ("Next Date", &editor.next_date, ScheduleField::NextDate),
        ];

        for (i, (label, value, field)) in fields.iter().enumerate() {
            let is_focused = editor.field_focus == *field;
            let border_style = if is_focused {
                Style::new().fg(Color::Yellow)
            } else {
                Style::new().fg(Color::DarkGray)
            };
            let field_block = Block::default()
                .borders(Borders::ALL)
                .border_style(border_style)
                .title(format!(" {} ", label));

            let display_value = if *field == ScheduleField::Category {
                editor.category_picker.input.text.as_str()
            } else {
                value.as_str()
            };

            let text = Paragraph::new(display_value).block(field_block);
            frame.render_widget(text, field_layout[i]);

            if is_focused && !editor.recurrence_picker_open {
                let cursor_x = field_layout[i].x + 1 + editor.cursor_pos as u16;
                let cursor_y = field_layout[i].y + 1;
                frame.set_cursor_position((cursor_x, cursor_y));
            }
        }

        if editor.field_focus == ScheduleField::Category && !editor.category_picker.filtered.is_empty() {
            let max_suggestions = 6;
            let num_suggestions = editor.category_picker.filtered.len().min(max_suggestions);
            let suggestions_height = (num_suggestions as u16 + 2).min(inner.height.saturating_sub(field_layout[1].y - inner.y + 3));
            let suggestions_area = Rect {
                x: field_layout[1].x,
                y: field_layout[1].y + 3,
                width: field_layout[1].width,
                height: suggestions_height,
            };

            frame.render_widget(Clear, suggestions_area);

            let suggestions_block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::new().fg(Color::Cyan));

            let items: Vec<ListItem> = editor.category_picker.filtered
                .iter()
                .take(max_suggestions)
                .map(|cat| ListItem::new(Line::from(cat.as_str())))
                .collect();

            let list = List::new(items)
                .block(suggestions_block)
                .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
                .highlight_symbol("> ");

            frame.render_stateful_widget(list, suggestions_area, &mut editor.category_picker.list_state.clone());
        }

        let recurrence_border = if editor.field_focus == ScheduleField::Recurrence {
            Style::new().fg(Color::Yellow)
        } else {
            Style::new().fg(Color::DarkGray)
        };
        let recurrence_block = Block::default()
            .borders(Borders::ALL)
            .border_style(recurrence_border)
            .title(" Recurrence (Enter to change) ");
        let recurrence_text = Paragraph::new(editor.recurrence.display()).block(recurrence_block);
        frame.render_widget(recurrence_text, field_layout[4]);

        if editor.recurrence_picker_open {
            let picker_width = 30.min(popup_width.saturating_sub(4));
            let picker_height = 10.min(popup_height.saturating_sub(10));
            let picker_area = Rect {
                x: popup_area.x + (popup_width - picker_width) / 2,
                y: popup_area.y + 12,
                width: picker_width,
                height: picker_height,
            };

            frame.render_widget(Clear, picker_area);

            let picker_block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::new().fg(Color::Cyan))
                .title(" Select Recurrence ");

            let picker_inner = picker_block.inner(picker_area);
            frame.render_widget(picker_block, picker_area);

            let options = Recurrence::all_options();
            let items: Vec<ListItem> = options.iter()
                .enumerate()
                .skip(editor.recurrence_index.saturating_sub(picker_height as usize / 2))
                .take(picker_height as usize - 2)
                .map(|(i, r)| {
                    let style = if i == editor.recurrence_index {
                        Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan)
                    } else {
                        Style::new()
                    };
                    ListItem::new(r.display()).style(style)
                })
                .collect();

            let list = List::new(items);
            frame.render_widget(list, picker_inner);
        }
    }

    fn render_match_popup(&mut self, frame: &mut Frame, area: Rect) {
        let Mode::ScheduleMatch(matcher) = &mut self.mode else { return };

        let popup_width = 80.min(area.width.saturating_sub(4));
        let popup_height = 20.min(area.height.saturating_sub(4));

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Match Transaction ")
            .title_style(Style::new().bold());

        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        if matcher.candidates.is_empty() {
            let text = Paragraph::new("No matching transactions found.\nPress Esc to cancel.")
                .style(Style::new().fg(Color::DarkGray));
            frame.render_widget(text, inner);
            return;
        }

        let items: Vec<ListItem> = matcher.candidates.iter()
            .map(|t| {
                let date = t.date.get(0..10).unwrap_or(&t.date);
                let amount_style = if t.amount < Decimal::ZERO {
                    Style::new().fg(Color::Red)
                } else {
                    Style::new().fg(Color::Green)
                };
                let line = Line::from(vec![
                    ratatui::text::Span::raw(format!("{} ", date)),
                    ratatui::text::Span::styled(format!("{:>10.2} ", t.amount), amount_style),
                    ratatui::text::Span::raw(truncate(&t.description, 35)),
                    ratatui::text::Span::raw(" "),
                    ratatui::text::Span::styled(truncate(&t.account_name, 15), Style::new().fg(Color::DarkGray)),
                ]);
                ListItem::new(line)
            })
            .collect();

        let list = List::new(items)
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, inner, &mut matcher.list_state);
    }

    fn render_footer(&self, frame: &mut Frame, area: Rect) {
        let footer_text = match &self.mode {
            Mode::Normal => {
                match self.view_mode {
                    ViewMode::Transactions => {
                        let selected = self.state.selected().map(|i| i + 1).unwrap_or(0);
                        let total = self.filtered_transactions.len();
                        format!(
                            " {}/{} | Space: clear | R: reconcile | c: category | e: accounts | q: quit",
                            selected, total
                        )
                    }
                    ViewMode::Budget => {
                        " e: accounts | h/l: month/panel | j/k: navigate | Enter: details | b: allowance | n: header | q: quit".to_string()
                    }
                    ViewMode::Schedule => {
                        let count = self.schedule_view.as_ref().map(|s| s.schedules.len()).unwrap_or(0);
                        let selected = self.schedule_view.as_ref()
                            .and_then(|s| s.table_state.selected())
                            .map(|i| i + 1)
                            .unwrap_or(0);
                        format!(
                            " {}/{} | e: accounts | j/k: navigate | n: new | e: edit | d: delete | m: match | q: quit",
                            selected, count
                        )
                    }
                }
            }
            Mode::CategoryEdit(_) => {
                " Type to search | ↑/↓: select | Enter: apply | Esc: cancel".to_string()
            }
            Mode::HeaderEdit(_) => {
                " Type header name | Enter: add | Esc: cancel".to_string()
            }
            Mode::AllowanceEdit(_) => {
                " j/k: select | Enter: apply | Type: manual | Esc: cancel".to_string()
            }
            Mode::ScheduleEdit(_) => {
                " Tab: next field | Enter: save | Esc: cancel".to_string()
            }
            Mode::ScheduleMatch(_) => {
                " ↑/↓: select | Enter: match | Esc: cancel".to_string()
            }
            Mode::ReconcileAccountSelect(_) => {
                " Type to search | ↑/↓: select | Enter: reconcile | Esc: cancel".to_string()
            }
            Mode::Reconciling(_) => {
                " Enter statement balance | Enter: reconcile | Esc: cancel".to_string()
            }
        };

        let footer = Text::raw(footer_text).style(Style::new().fg(Color::DarkGray));
        frame.render_widget(footer, area);
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
    use rust_decimal_macros::dec;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    fn key_with_modifiers(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent {
            code,
            modifiers,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    fn test_app() -> App {
        let transactions = vec![
            Transaction {
                id: "t1".to_string(),
                account_name: "Checking".to_string(),
                date: "2024-01-15".to_string(),
                description: "Test".to_string(),
                category_name: "Food".to_string(),
                user_category: None,
                amount: Decimal::ZERO,
                balance: Decimal::ZERO,
                currency: "DKK".to_string(),
                cleared: false,
                reconciled: false,
            },
        ];
        let accounts = vec![Account {
            name: "Checking".to_string(),
            balance: Decimal::ZERO,
            currency: "DKK".to_string(),
        }];
        let db_path = std::path::PathBuf::from("/tmp/test.db");
        App::new(transactions, accounts, vec![], vec![], vec![], vec![], vec![], db_path)
    }

    fn test_transaction(id: &str, account: &str, date: &str, desc: &str, category: &str, amount: Decimal) -> Transaction {
        Transaction {
            id: id.into(),
            account_name: account.into(),
            date: date.into(),
            description: desc.into(),
            category_name: category.into(),
            user_category: None,
            amount,
            balance: dec!(1000),
            currency: "DKK".into(),
            cleared: false,
            reconciled: false,
        }
    }

    fn test_account(name: &str, balance: Decimal) -> Account {
        Account {
            name: name.into(),
            balance,
            currency: "DKK".into(),
        }
    }

    #[test]
    fn test_quit_action() {
        let app = test_app();
        assert_eq!(app.map_event(key(KeyCode::Char('q'))), Action::Quit);
    }

    #[test]
    fn test_navigation_actions() {
        let app = test_app();
        assert_eq!(app.map_event(key(KeyCode::Char('j'))), Action::NavigateDown);
        assert_eq!(app.map_event(key(KeyCode::Down)), Action::NavigateDown);
        assert_eq!(app.map_event(key(KeyCode::Char('k'))), Action::NavigateUp);
        assert_eq!(app.map_event(key(KeyCode::Up)), Action::NavigateUp);
        assert_eq!(app.map_event(key(KeyCode::Char('h'))), Action::NavigateLeft);
        assert_eq!(app.map_event(key(KeyCode::Left)), Action::NavigateLeft);
        assert_eq!(app.map_event(key(KeyCode::Char('l'))), Action::NavigateRight);
        assert_eq!(app.map_event(key(KeyCode::Right)), Action::NavigateRight);
    }

    #[test]
    fn test_page_navigation_actions() {
        let mut app = test_app();
        app.focus = Focus::Transactions;
        assert_eq!(app.map_event(key(KeyCode::Char('d'))), Action::PageDown);
        assert_eq!(app.map_event(key(KeyCode::PageDown)), Action::PageDown);
        assert_eq!(app.map_event(key(KeyCode::Char('u'))), Action::PageUp);
        assert_eq!(app.map_event(key(KeyCode::PageUp)), Action::PageUp);
        assert_eq!(app.map_event(key(KeyCode::Char('g'))), Action::Home);
        assert_eq!(app.map_event(key(KeyCode::Home)), Action::Home);
        assert_eq!(app.map_event(key(KeyCode::Char('G'))), Action::End);
        assert_eq!(app.map_event(key(KeyCode::End)), Action::End);
    }

    #[test]
    fn test_move_account_actions() {
        let app = test_app();
        assert_eq!(app.map_event(key(KeyCode::Char('J'))), Action::MoveAccountDown);
        assert_eq!(app.map_event(key(KeyCode::Char('K'))), Action::MoveAccountUp);
    }

    #[test]
    fn test_toggle_panel_with_ctrl_e() {
        let app = test_app();
        assert_eq!(
            app.map_event(key_with_modifiers(KeyCode::Char('e'), KeyModifiers::CONTROL)),
            Action::TogglePanel
        );
    }

    #[test]
    fn test_esc_closes_modal() {
        let app = test_app();
        assert_eq!(app.map_event(key(KeyCode::Esc)), Action::CloseModal);
    }

    #[test]
    fn test_category_edit_mode_mapping() {
        let mut app = test_app();
        app.mode = Mode::CategoryEdit(CategoryPicker::new(vec!["Food".to_string()]));

        assert_eq!(app.map_event(key(KeyCode::Esc)), Action::CloseModal);
        assert_eq!(app.map_event(key(KeyCode::Enter)), Action::ApplyCategory);
        assert_eq!(app.map_event(key(KeyCode::Down)), Action::NavigateDown);
        assert_eq!(app.map_event(key(KeyCode::Up)), Action::NavigateUp);
    }

    #[test]
    fn test_reconciling_mode_mapping() {
        let mut app = test_app();
        app.mode = Mode::Reconciling(ReconciliationState {
            account_name: "Checking".to_string(),
            input: String::new(),
            cleared_balance: Decimal::ZERO,
            reconciled_balance: Decimal::ZERO,
        });

        assert_eq!(app.map_event(key(KeyCode::Esc)), Action::CloseModal);
        assert_eq!(app.map_event(key(KeyCode::Enter)), Action::FinishReconciliation);
        assert_eq!(app.map_event(key(KeyCode::Backspace)), Action::InputBackspace);
        assert_eq!(app.map_event(key(KeyCode::Char('5'))), Action::InputChar('5'));
        assert_eq!(app.map_event(key(KeyCode::Char('.'))), Action::InputChar('.'));
    }

    #[test]
    fn test_unknown_key_returns_noop() {
        let app = test_app();
        assert_eq!(app.map_event(key(KeyCode::F(1))), Action::Noop);
        assert_eq!(app.map_event(key(KeyCode::F(12))), Action::Noop);
    }

    #[test]
    fn test_app_empty_state() {
        let app = App::new(
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            std::path::PathBuf::from("/tmp/test.db"),
        );

        assert!(app.filtered_transactions.is_empty());
        assert!(app.all_transactions.is_empty());
        assert_eq!(app.state.selected(), None);
    }

    #[test]
    fn test_app_with_transactions() {
        let transactions = vec![
            test_transaction("1", "Checking", "2025-01-15", "Coffee", "Food", dec!(-5)),
            test_transaction("2", "Checking", "2025-01-16", "Salary", "Income", dec!(1000)),
        ];
        let accounts = vec![test_account("Checking", dec!(995))];

        let app = App::new(
            transactions,
            accounts,
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            std::path::PathBuf::from("/tmp/test.db"),
        );

        assert_eq!(app.all_transactions.len(), 2);
        assert_eq!(app.filtered_transactions.len(), 2);
        assert_eq!(app.state.selected(), Some(0));
    }

    #[test]
    fn test_app_selected_transaction() {
        let transactions = vec![
            test_transaction("1", "Checking", "2025-01-15", "Coffee", "Food", dec!(-5)),
            test_transaction("2", "Checking", "2025-01-16", "Lunch", "Food", dec!(-10)),
        ];

        let app = App::new(
            transactions,
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            std::path::PathBuf::from("/tmp/test.db"),
        );

        let selected = app.selected_transaction();
        assert!(selected.is_some());
        assert_eq!(selected.unwrap().id, "1");
    }

    #[test]
    fn test_truncate_short_string() {
        assert_eq!(truncate("hello", 10), "hello");
    }

    #[test]
    fn test_truncate_exact_length() {
        assert_eq!(truncate("hello", 5), "hello");
    }

    #[test]
    fn test_truncate_long_string() {
        assert_eq!(truncate("hello world", 8), "hello w…");
    }

    #[test]
    fn test_truncate_unicode() {
        assert_eq!(truncate("æøåæøå", 4), "æøå…");
    }
}

