use crossterm::event::{MouseButton, MouseEventKind};

use crate::components::budget::BudgetClickAction;
use crate::modals::Modal;
use crate::navigation::{MOUSE_SCROLL_LINES, mouse_to_list_index, point_in_rect};

use super::{ActiveModal, App, DragState, Focus, MAX_PANEL_WIDTH, MIN_PANEL_WIDTH, ViewMode};

impl App {
    pub(super) fn handle_mouse(&mut self, mouse: crossterm::event::MouseEvent, term_width: u16) {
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
                if self.drag_state != DragState::None {
                    let _ = self
                        .repo
                        .save_panel_sizes(self.left_panel_width, self.right_panel_width);
                }
                self.drag_state = DragState::None;
            }
            _ => {}
        }
    }

    fn handle_mouse_scroll(&mut self, col: u16, row: u16, delta: i16) {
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
}
