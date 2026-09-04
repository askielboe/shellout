use color_eyre::Result;
use crossterm::event::{self, KeyCode, KeyModifiers};

use crate::action::Action;
use crate::modals::{Modal, ModalResult, TextEditorKind};
use crate::navigation::{ListNavigable, handle_list_navigation_key};

use super::{ActiveModal, App, Focus, ViewMode, dummy_state};

impl App {
    pub(crate) fn handle_modal_key(&mut self, key: event::KeyEvent) -> Result<bool> {
        let result = match &mut self.active_modal {
            ActiveModal::CategoryPicker(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::TextEditor(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::BudgetEditor(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::ScheduleEditor(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::TransactionMatcher(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::TargetEditor(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::SimilarTransactions(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::ScrollableText(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::Confirm(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::BulkBudgetPicker(modal) => modal.handle_key(key, &dummy_state()),
            ActiveModal::CategoryDeletePicker(modal) => modal.handle_key(key, &dummy_state()),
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
                        | TextEditorKind::RenameSchedulePayee(_)
                        | TextEditorKind::EditNote(_, _) => {}
                    }
                    self.save_category_order();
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
        if self.view_mode == ViewMode::Settings
            && let Some(ref settings) = self.settings_view
            && settings.editing_key.is_some()
        {
            return self.handle_settings_key(key);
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

        // Check if any filter is showing (editing or has text applied)
        let filter_showing = match self.view_mode {
            ViewMode::Transactions => self.transaction_filter.should_show(),
            ViewMode::Budget => self
                .budget_view
                .as_ref()
                .is_some_and(|b| b.filter.should_show()),
            ViewMode::Schedule => self
                .schedule_view
                .as_ref()
                .is_some_and(|s| s.filter.should_show()),
            ViewMode::Settings => false,
        };

        // Check if a filter is actively being edited (receiving text input)
        let filter_editing = match self.view_mode {
            ViewMode::Transactions => self.transaction_filter.is_editing(),
            ViewMode::Budget => self
                .budget_view
                .as_ref()
                .is_some_and(|b| b.filter.is_editing()),
            ViewMode::Schedule => self
                .schedule_view
                .as_ref()
                .is_some_and(|s| s.filter.is_editing()),
            ViewMode::Settings => false,
        };

        // When a filter is being edited, only handle Ctrl+Q globally;
        // all other keys go to the view-specific handler for filter input
        if filter_editing {
            return match key.code {
                KeyCode::Char('q') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::Quit,
                _ => match self.view_mode {
                    ViewMode::Transactions => self.handle_transactions_key(key),
                    ViewMode::Budget => self.handle_budget_key(key),
                    ViewMode::Schedule => self.handle_schedule_key(key),
                    ViewMode::Settings => self.handle_settings_key(key),
                },
            };
        }

        match key.code {
            KeyCode::Char('q') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::Quit,
            // Only close panel if no filter is showing; let view-specific handlers clear filters
            KeyCode::Esc if !filter_showing => Action::ClosePanel,
            KeyCode::Tab | KeyCode::BackTab if self.panel_open => Action::SwitchFocus,
            KeyCode::Left => Action::NavigateLeft,
            KeyCode::Right => Action::NavigateRight,
            KeyCode::Char('h') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Action::FocusLeft
            }
            KeyCode::Char('l') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Action::FocusRight
            }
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
            KeyCode::Char('h') => Action::FocusLeft,
            KeyCode::Char('l') => Action::FocusRight,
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
        // Handle filter editing mode first
        if self.transaction_filter.is_editing() {
            // Capture selection before Esc clears the filter
            let selected_all_idx = if key.code == KeyCode::Esc {
                self.selected_transaction_all_idx()
            } else {
                None
            };
            if self.transaction_filter.handle_key(key.code) {
                self.update_filter();
                // Restore selection if Esc was pressed
                if let Some(all_idx) = selected_all_idx {
                    self.select_transaction_by_all_idx(all_idx);
                }
                return Action::Noop;
            }
        }

        // Handle Esc when filter is applied but not editing
        if key.code == KeyCode::Esc && self.transaction_filter.has_filter() {
            // Preserve selection before clearing filter
            let selected_all_idx = self.selected_transaction_all_idx();
            self.transaction_filter.deactivate();
            self.update_filter();
            // Restore selection and center view
            if let Some(all_idx) = selected_all_idx {
                self.select_transaction_by_all_idx(all_idx);
            }
            return Action::Noop;
        }

        let is_visual = self.transactions_view.is_visual_mode();

        let result =
            handle_list_navigation_key(&mut self.transactions_view, key, self.pending_nav_key);
        self.pending_nav_key = result.pending;
        if let Some(action) = result.action {
            return action;
        }

        match key.code {
            KeyCode::Char('h') => Action::FocusLeft,
            KeyCode::Char('l') => Action::FocusRight,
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
            KeyCode::Char('/') | KeyCode::Char('-') => {
                self.transaction_filter.activate();
                Action::Noop
            }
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
            KeyCode::Char('e') => {
                if let Some(t) = self.selected_transaction() {
                    Action::OpenEditNote(t.id.clone())
                } else {
                    Action::Noop
                }
            }
            KeyCode::Char('o') => {
                let next_col = self.transactions_view.sort_column.next();
                Action::CycleTransactionSort(next_col)
            }
            KeyCode::Char('O') => Action::CycleTransactionSort(self.transactions_view.sort_column),
            KeyCode::Char('.') => Action::Repeat,
            // Approve the inline category suggestion at rank 0/1/2 for the
            // selected uncategorized transaction (ranks < suggestions::MAX_SUGGESTIONS;
            // out-of-range ranks no-op via bounds-checked cache lookup). Filter
            // editing returns early above, so digits typed into the filter box
            // are unaffected.
            KeyCode::Char('1') => Action::ApproveSuggestion(0),
            KeyCode::Char('2') => Action::ApproveSuggestion(1),
            KeyCode::Char('3') => Action::ApproveSuggestion(2),
            _ => Action::Noop,
        }
    }

    fn handle_budget_key(&mut self, key: event::KeyEvent) -> Action {
        // Handle filter editing mode first
        if let Some(ref mut budget) = self.budget_view
            && budget.filter.is_editing()
        {
            // Esc clears filter, so center view after to keep selection visible
            let is_esc = key.code == KeyCode::Esc;
            if budget.filter.handle_key(key.code) {
                budget.update_filter();
                if is_esc {
                    budget.center();
                }
                return Action::Noop;
            }
        }

        // Handle Esc when filter is applied but not editing
        if key.code == KeyCode::Esc
            && let Some(ref mut budget) = self.budget_view
            && budget.filter.has_filter()
        {
            budget.filter.deactivate();
            budget.update_filter();
            budget.center();
            return Action::Noop;
        }

        if let Some(ref mut budget) = self.budget_view {
            let result = handle_list_navigation_key(budget, key, self.pending_nav_key);
            self.pending_nav_key = result.pending;
            if result.action.is_some() {
                self.reset_category_panel();
                return Action::Noop;
            }
        }

        match key.code {
            KeyCode::Char('h') => Action::FocusLeft,
            KeyCode::Char('l') => Action::FocusRight,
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
            KeyCode::Char('O') => Action::ToggleInflowCategory,
            KeyCode::F(1) => Action::OpenBudgetHelp,
            KeyCode::Char('.') => Action::GoToCurrentMonth,
            KeyCode::Char(' ') => Action::ApproveCategoryTransactions,
            KeyCode::Char('/') => {
                if let Some(ref mut budget) = self.budget_view {
                    budget.filter.activate();
                }
                Action::Noop
            }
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
            KeyCode::Char('h') => Action::FocusLeft,
            KeyCode::Char('l') => Action::FocusRight,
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
            KeyCode::Char('S') => Action::OpenScheduleEditorFromTransaction,
            KeyCode::Char('e') => {
                if let Some(t) = self.category_panel_selected_transaction() {
                    Action::OpenEditNote(t.id.clone())
                } else {
                    Action::Noop
                }
            }
            KeyCode::Char('.') => Action::Repeat,
            _ => Action::Noop,
        }
    }

    fn handle_schedule_key(&mut self, key: event::KeyEvent) -> Action {
        use crate::components::schedule::ScheduleSection;

        // Handle filter editing mode first
        if let Some(ref mut schedule) = self.schedule_view
            && schedule.filter.is_editing()
        {
            // Esc clears filter, so center view after to keep selection visible
            let is_esc = key.code == KeyCode::Esc;
            if schedule.filter.handle_key(key.code) {
                schedule.update_filter();
                if is_esc {
                    schedule.center();
                }
                return Action::Noop;
            }
        }

        // Handle Esc when filter is applied but not editing
        if key.code == KeyCode::Esc
            && let Some(ref mut schedule) = self.schedule_view
            && schedule.filter.has_filter()
        {
            schedule.filter.deactivate();
            schedule.update_filter();
            schedule.center();
            return Action::Noop;
        }

        if let Some(ref mut schedule) = self.schedule_view {
            let result = handle_list_navigation_key(schedule, key, self.pending_nav_key);
            self.pending_nav_key = result.pending;
            if let Some(action) = result.action {
                return action;
            }
        }

        match key.code {
            KeyCode::Char('h') => Action::FocusLeft,
            KeyCode::Char('l') => Action::FocusRight,
            KeyCode::Tab => {
                if let Some(ref mut schedule) = self.schedule_view {
                    schedule.toggle_section();
                }
                Action::Noop
            }
            KeyCode::Char('/') => {
                if let Some(ref mut schedule) = self.schedule_view {
                    schedule.filter.activate();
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
            if settings.editing_key.is_some() {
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
            SettingKey::BufferTarget => {
                Action::SaveBufferTarget(if value.is_empty() { None } else { Some(value) })
            }
            SettingKey::SynciToken => {
                Action::SaveSynciToken(if value.is_empty() { None } else { Some(value) })
            }
        }
    }
}
