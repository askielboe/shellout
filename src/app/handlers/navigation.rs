use color_eyre::Result;
use rusqlite::Connection;

use crate::action::Action;
use crate::components::budget::DEFAULT_VISIBLE_MONTHS;
use crate::db::{archive_account, save_account_order, unarchive_account};

use super::super::{App, Focus, ViewMode};

impl App {
    pub(crate) fn handle_navigation_action(&mut self, action: Action) -> Result<()> {
        match action {
            Action::TogglePanel => self.toggle_panel(),
            Action::ClosePanel => {
                if self.focus == Focus::CategoryPanel {
                    self.focus = Focus::Main;
                } else if self.category_panel_open {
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
                    Focus::CategoryPanel => Focus::Main,
                };
            }
            Action::SelectItem => {
                self.focus = Focus::Main;
            }
            Action::NavigateLeft => {
                if let ViewMode::Budget = self.view_mode {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.previous_month(&self.all_transactions, &self.archived_account_names);
                        budget.ensure_selected_visible(DEFAULT_VISIBLE_MONTHS);
                        self.reload_budgets();
                        self.reset_category_panel();
                    }
                }
            }
            Action::NavigateRight => {
                if let ViewMode::Budget = self.view_mode {
                    if let Some(ref mut budget) = self.budget_view {
                        budget.next_month(&self.all_transactions, &self.archived_account_names);
                        budget.ensure_selected_visible(DEFAULT_VISIBLE_MONTHS);
                        self.reload_budgets();
                        self.reset_category_panel();
                    }
                }
            }
            Action::FocusLeft => {
                if self.focus == Focus::CategoryPanel {
                    self.focus = Focus::Main;
                } else if self.focus == Focus::Main {
                    if !self.panel_open {
                        self.panel_open = true;
                    }
                    self.focus = Focus::Accounts;
                }
            }
            Action::FocusRight => {
                if self.focus == Focus::Accounts {
                    self.focus = Focus::Main;
                } else if self.focus == Focus::Main
                    && self.view_mode == ViewMode::Budget
                    && self.category_panel_open
                {
                    self.focus = Focus::CategoryPanel;
                    self.reset_category_panel();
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
                        self.with_db(|conn| {
                            save_account_order(conn, &self.account_panel.get_order())
                        })?;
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
                        self.with_db(|conn| {
                            save_account_order(conn, &self.account_panel.get_order())
                        })?;
                    }
                    self.update_filter();
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn handle_archive_action(&mut self) -> Result<()> {
        if self.focus != Focus::Accounts {
            return Ok(());
        }
        let Some(account_name) = self.account_panel.selected_account().map(|s| s.to_string())
        else {
            return Ok(());
        };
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
        Ok(())
    }
}
