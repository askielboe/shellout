use color_eyre::Result;
use crossterm::event::{self, KeyCode, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::Line,
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph},
};

use crate::action::Action;
use crate::modals::{Modal, ModalResult, TextEditorKind};
use crate::navigation::handle_list_navigation_key;
use crate::picker::AccountPicker;

use super::{ActiveModal, App, Focus, ViewMode, dummy_state};

impl App {
    pub(crate) fn handle_modal_key(&mut self, key: event::KeyEvent) -> Result<bool> {
        let result = match &mut self.active_modal {
            ActiveModal::CategoryPicker(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::TextEditor(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::BudgetEditor(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::ScheduleEditor(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::TransactionMatcher(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::Reconciliation(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::TargetEditor(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::TransactionSearch(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::CategorySearch(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::SimilarTransactions(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::ScrollableText(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::Confirm(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::BulkBudgetPicker(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::CategoryDeletePicker(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::AccountPicker(picker) => handle_account_picker_key(picker, key),
            ActiveModal::None => ModalResult::Continue,
        };

        self.process_modal_result(result)
    }

    pub(crate) fn process_modal_result(&mut self, result: ModalResult) -> Result<bool> {
        match result {
            ModalResult::Close => {
                self.active_modal = ActiveModal::None;
                Ok(false)
            }
            ModalResult::Action(Action::ApplyCategory(ref name))
                if matches!(self.active_modal, ActiveModal::TextEditor(_)) =>
            {
                if let ActiveModal::TextEditor(ref editor) = self.active_modal
                    && let Some(ref mut budget) = self.budget_view
                {
                    match &editor.kind {
                        TextEditorKind::Header => budget.add_header(
                            name.clone(),
                            &self.all_transactions,
                            &self.archived_account_names,
                        ),
                        TextEditorKind::Category => budget.add_category(
                            name.clone(),
                            &self.all_transactions,
                            &self.archived_account_names,
                        ),
                        TextEditorKind::RenameHeader(_)
                        | TextEditorKind::RenameCategory(_)
                        | TextEditorKind::RenamePayee(_)
                        | TextEditorKind::RenameSchedulePayee(_) => {}
                    }
                    self.category_order = budget.category_order.clone();
                    if let Err(e) = self.save_category_order() {
                        eprintln!("Failed to save category order: {}", e);
                    }
                }
                self.active_modal = ActiveModal::None;
                Ok(false)
            }
            ModalResult::Action(action) => {
                let result = self.handle_action(action);
                self.active_modal = ActiveModal::None;
                result
            }
            ModalResult::Continue => Ok(false),
        }
    }

    pub(crate) fn map_key_to_action(&mut self, key: event::KeyEvent) -> Action {
        if self.view_mode == ViewMode::Settings {
            if let Some(ref settings) = self.settings_view {
                if settings.editing {
                    return self.handle_settings_key(key);
                }
            }
        }

        if key.code == KeyCode::Esc
            && self.view_mode == ViewMode::Transactions
            && self.focus == Focus::Main
            && self.transactions_view.is_visual_mode()
        {
            self.transactions_view.exit_visual_mode();
            return Action::Noop;
        }

        if key.code == KeyCode::Esc
            && self.focus == Focus::CategoryPanel
            && self.category_panel_view.is_visual_mode()
        {
            self.category_panel_view.exit_visual_mode();
            return Action::Noop;
        }

        match key.code {
            KeyCode::Char('q') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::Quit,
            KeyCode::Esc => Action::ClosePanel,
            KeyCode::Tab | KeyCode::BackTab if self.panel_open => Action::SwitchFocus,
            KeyCode::Left => Action::NavigateLeft,
            KeyCode::Right => Action::NavigateRight,
            KeyCode::Char('h') => Action::FocusLeft,
            KeyCode::Char('l') => Action::FocusRight,
            KeyCode::Char('?') => Action::OpenHelp,
            KeyCode::Char('u') if !key.modifiers.contains(KeyModifiers::CONTROL) => Action::Undo,
            KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::Redo,
            KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::JumpBack,
            KeyCode::Char('i') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Action::JumpForward
            }
            _ => {
                if self.focus == Focus::Accounts {
                    self.handle_account_panel_key(key)
                } else if self.focus == Focus::CategoryPanel {
                    self.handle_category_panel_key(key)
                } else {
                    match self.view_mode {
                        ViewMode::Transactions => self.handle_transactions_key(key),
                        ViewMode::Budget => self.handle_budget_key(key),
                        ViewMode::Schedule => self.handle_schedule_key(key),
                        ViewMode::Settings => self.handle_settings_key(key),
                    }
                }
            }
        }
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
            KeyCode::Enter => {
                if self.account_panel.is_archived_header_selected() {
                    self.account_panel.toggle_archived_fold();
                    Action::Noop
                } else {
                    Action::SelectItem
                }
            }
            KeyCode::Char('A') => Action::ToggleArchive,
            _ => Action::Noop,
        }
    }

    fn handle_transactions_key(&mut self, key: event::KeyEvent) -> Action {
        let is_visual = self.transactions_view.is_visual_mode();

        let result =
            handle_list_navigation_key(&mut self.transactions_view, key, self.pending_nav_key);
        self.pending_nav_key = result.pending;
        if let Some(action) = result.action {
            return action;
        }

        match key.code {
            KeyCode::Char('v') => {
                if is_visual {
                    self.transactions_view.exit_visual_mode();
                } else {
                    self.transactions_view.enter_visual_mode();
                }
                Action::Noop
            }
            KeyCode::Char('c') => {
                if is_visual {
                    Action::OpenCategoryPickerBulk
                } else {
                    Action::OpenCategoryPicker
                }
            }
            KeyCode::Char(' ') => {
                if is_visual {
                    Action::ToggleClearedBulk
                } else {
                    Action::ToggleCleared
                }
            }
            KeyCode::Char('m') => {
                if is_visual {
                    Action::ToggleNextMonthBulk
                } else {
                    Action::ToggleNextMonth
                }
            }
            KeyCode::Char('R') => Action::OpenReconciliation,
            KeyCode::Char('/') | KeyCode::Char('-') => Action::OpenTransactionSearch,
            KeyCode::Char('H') => Action::ToggleHideCleared,
            KeyCode::Char('s') => Action::OpenSimilarTransactions,
            KeyCode::Char('S') => Action::OpenScheduleEditorFromTransaction,
            KeyCode::Char('r') => {
                if let Some(t) = self.selected_transaction() {
                    Action::OpenRenamePayee(t.description.clone())
                } else {
                    Action::Noop
                }
            }
            KeyCode::Char('o') => {
                let next_col = self.transactions_view.sort_column.next();
                Action::CycleTransactionSort(next_col)
            }
            KeyCode::Char('O') => Action::CycleTransactionSort(self.transactions_view.sort_column),
            _ => Action::Noop,
        }
    }

    fn handle_budget_key(&mut self, key: event::KeyEvent) -> Action {
        if let Some(ref mut budget) = self.budget_view {
            let result = handle_list_navigation_key(budget, key, self.pending_nav_key);
            self.pending_nav_key = result.pending;
            if result.action.is_some() {
                self.reset_category_panel();
                return Action::Noop;
            }
        }

        match key.code {
            KeyCode::Char('J') => Action::MoveDown,
            KeyCode::Char('K') => Action::MoveUp,
            KeyCode::Char('n') => Action::OpenCategoryEditor,
            KeyCode::Char('N') => Action::OpenHeaderEditor,
            KeyCode::Char('x') => {
                if let Some(ref budget) = self.budget_view {
                    if budget.selected_header().is_some() {
                        Action::ConfirmDeleteHeader
                    } else if budget.selected_category().is_some() {
                        Action::ConfirmDeleteCategory
                    } else {
                        Action::Noop
                    }
                } else {
                    Action::Noop
                }
            }
            KeyCode::Char('b') => Action::OpenBudgetEditor,
            KeyCode::Char('B') => Action::OpenBulkBudgetPicker,
            KeyCode::Char('t') => Action::OpenTargetEditor,
            KeyCode::Char('H') => Action::ToggleHidden,
            KeyCode::Char('I') => Action::ToggleIgnored,
            KeyCode::Char('O') => Action::ToggleRollover,
            KeyCode::F(1) => Action::OpenBudgetHelp,
            KeyCode::Char('.') => Action::GoToCurrentMonth,
            KeyCode::Char('/') => Action::OpenCategorySearch,
            KeyCode::Char('r') => {
                if let Some(ref budget) = self.budget_view {
                    if let Some(header) = budget.selected_header() {
                        Action::OpenRenameHeader(header.to_string())
                    } else if let Some(category) = budget.selected_category() {
                        Action::OpenRenameCategory(category.to_string())
                    } else {
                        Action::Noop
                    }
                } else {
                    Action::Noop
                }
            }
            KeyCode::Enter => {
                if let Some(ref budget) = self.budget_view {
                    if budget.selected_header().is_some() {
                        Action::ToggleFold
                    } else {
                        Action::ToggleCategoryPanel
                    }
                } else {
                    Action::Noop
                }
            }
            _ => Action::Noop,
        }
    }

    fn handle_category_panel_key(&mut self, key: event::KeyEvent) -> Action {
        let is_visual = self.category_panel_view.is_visual_mode();

        let result =
            handle_list_navigation_key(&mut self.category_panel_view, key, self.pending_nav_key);
        self.pending_nav_key = result.pending;
        if let Some(action) = result.action {
            return action;
        }

        match key.code {
            KeyCode::Char('v') => {
                if is_visual {
                    self.category_panel_view.exit_visual_mode();
                } else {
                    self.category_panel_view.enter_visual_mode();
                }
                Action::Noop
            }
            KeyCode::Char(' ') => {
                if is_visual {
                    Action::ToggleClearedBulk
                } else {
                    Action::ToggleCleared
                }
            }
            KeyCode::Char('m') => {
                if is_visual {
                    Action::ToggleNextMonthBulk
                } else {
                    Action::ToggleNextMonth
                }
            }
            KeyCode::Char('c') => {
                if is_visual {
                    Action::OpenCategoryPickerBulk
                } else {
                    Action::OpenCategoryPicker
                }
            }
            KeyCode::Enter => {
                if let Some(t) = self.category_panel_selected_transaction() {
                    Action::NavigateToTransaction(t.id.clone())
                } else {
                    Action::Noop
                }
            }
            _ => Action::Noop,
        }
    }

    fn handle_schedule_key(&mut self, key: event::KeyEvent) -> Action {
        use crate::components::schedule::ScheduleSection;

        if let Some(ref mut schedule) = self.schedule_view {
            let result = handle_list_navigation_key(schedule, key, self.pending_nav_key);
            self.pending_nav_key = result.pending;
            if let Some(action) = result.action {
                return action;
            }
        }

        match key.code {
            KeyCode::Tab => {
                if let Some(ref mut schedule) = self.schedule_view {
                    schedule.toggle_section();
                }
                Action::Noop
            }
            KeyCode::Char('n') => Action::OpenScheduleEditor,
            KeyCode::Char('e') => Action::EditSchedule,
            KeyCode::Char('x') => Action::ConfirmDeleteSchedule,
            KeyCode::Char('m') => Action::OpenTransactionMatcher,
            KeyCode::Enter => {
                if let Some(ref schedule) = self.schedule_view {
                    if schedule.section == ScheduleSection::Suggestions {
                        Action::OpenScheduleEditorFromSuggestion
                    } else {
                        Action::Noop
                    }
                } else {
                    Action::Noop
                }
            }
            KeyCode::Char('I') => {
                if let Some(ref schedule) = self.schedule_view
                    && schedule.section == ScheduleSection::Suggestions
                    && let Some(suggestion) = schedule.selected_suggestion()
                {
                    return Action::IgnoreRecurringSuggestion(suggestion.id.clone());
                }
                Action::Noop
            }
            KeyCode::Char('r') => {
                if let Some(ref schedule) = self.schedule_view
                    && schedule.section == ScheduleSection::Schedules
                    && let Some(selected) = schedule.selected()
                {
                    return Action::OpenRenameSchedulePayee(selected.description.clone());
                }
                Action::Noop
            }
            KeyCode::Char('o') => {
                if let Some(ref schedule) = self.schedule_view {
                    let next_col = schedule.sort_column.next();
                    Action::CycleScheduleSort(next_col)
                } else {
                    Action::Noop
                }
            }
            KeyCode::Char('O') => {
                if let Some(ref schedule) = self.schedule_view {
                    Action::CycleScheduleSort(schedule.sort_column)
                } else {
                    Action::Noop
                }
            }
            _ => Action::Noop,
        }
    }

    fn handle_settings_key(&mut self, key: event::KeyEvent) -> Action {
        if let Some(ref mut settings) = self.settings_view {
            if settings.editing {
                match key.code {
                    KeyCode::Enter => {
                        if let Some((setting_key, value)) = settings.confirm_editing() {
                            return Self::setting_key_to_action(setting_key, value);
                        }
                        return Action::Noop;
                    }
                    KeyCode::Esc => {
                        settings.cancel_editing();
                        return Action::Noop;
                    }
                    KeyCode::Backspace => {
                        settings.pop_char();
                        return Action::Noop;
                    }
                    KeyCode::Char(c) => {
                        settings.push_char(c);
                        return Action::Noop;
                    }
                    _ => return Action::Noop,
                }
            } else {
                match key.code {
                    KeyCode::Enter => {
                        settings.start_editing();
                        return Action::Noop;
                    }
                    KeyCode::Char('x') => {
                        if let Some((setting_key, value)) = settings.clear_value() {
                            return Self::setting_key_to_action(setting_key, value);
                        }
                        return Action::Noop;
                    }
                    KeyCode::Char('j') | KeyCode::Down => {
                        settings.move_down();
                        return Action::Noop;
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        settings.move_up();
                        return Action::Noop;
                    }
                    _ => return Action::Noop,
                }
            }
        }
        Action::Noop
    }

    fn setting_key_to_action(
        setting_key: crate::components::settings::SettingKey,
        value: String,
    ) -> Action {
        use crate::components::settings::SettingKey;

        match setting_key {
            SettingKey::BudgetStartDate => {
                Action::SaveBudgetStartDate(if value.is_empty() { None } else { Some(value) })
            }
            SettingKey::SyncUsername => Action::SaveSyncSetting(
                "username".to_string(),
                if value.is_empty() { None } else { Some(value) },
            ),
            SettingKey::SyncPassword => Action::SaveSyncSetting(
                "password".to_string(),
                if value.is_empty() { None } else { Some(value) },
            ),
        }
    }
}

pub(crate) fn handle_account_picker_key(
    picker: &mut AccountPicker,
    key: event::KeyEvent,
) -> ModalResult {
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

pub(crate) fn render_account_picker_popup(
    frame: &mut Frame,
    area: Rect,
    picker: &mut AccountPicker,
) {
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

    let layout = Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).split(inner);

    let input_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Yellow))
        .title(" Search ");

    let input_text = Paragraph::new(picker.input.text.as_str()).block(input_block);
    frame.render_widget(input_text, layout[0]);

    let cursor_x = layout[0].x + 1 + picker.input.cursor_display_offset() as u16;
    let cursor_y = layout[0].y + 1;
    frame.set_cursor_position((cursor_x, cursor_y));

    let items: Vec<ListItem> = picker
        .filtered
        .iter()
        .take(popup_height.saturating_sub(5) as usize)
        .map(|acc| ListItem::new(Line::from(acc.as_str())))
        .collect();

    let list = List::new(items)
        .highlight_style(
            Style::new()
                .add_modifier(Modifier::REVERSED)
                .fg(Color::Cyan),
        )
        .highlight_symbol("> ");

    frame.render_stateful_widget(list, layout[1], &mut picker.list_state);
}
