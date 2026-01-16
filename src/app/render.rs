use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Sparkline},
    Frame,
};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use crate::components::{Component, Footer};
use crate::modals::Modal;
use crate::utils::{calculate_category_stats, truncate};

use super::keys::render_account_picker_popup;
use super::{create_temp_state, dummy_state, ActiveModal, App, Focus, ViewMode};

impl App {
    pub(crate) fn render_account_panel(&mut self, frame: &mut Frame, area: Rect) {
        self.account_panel.render(frame, area, &dummy_state(), self.focus == Focus::Accounts);
    }

    pub(crate) fn render_transactions(&mut self, frame: &mut Frame, area: Rect) {
        let state = create_temp_state(&self.all_transactions, &self.filtered_indices);
        self.transactions_view.budget_start_date = self.budget_start_date.clone();
        self.transactions_view.render(frame, area, &state, self.focus == Focus::Main);
    }

    pub(crate) fn render_budget(&mut self, frame: &mut Frame, area: Rect) {
        if let Some(ref mut budget) = self.budget_view {
            budget.render(frame, area, &dummy_state(), self.focus == Focus::Main);
        }
    }

    pub(crate) fn render_schedule(&mut self, frame: &mut Frame, area: Rect) {
        if let Some(ref mut schedule) = self.schedule_view {
            schedule.render(frame, area, &dummy_state(), self.focus == Focus::Main);
        }
    }


    pub(crate) fn render_settings(&mut self, frame: &mut Frame, area: Rect) {
        if let Some(ref mut settings) = self.settings_view {
            settings.render(frame, area, &dummy_state(), self.focus == Focus::Main);
        }
    }

    pub(crate) fn render_category_detail(&mut self, frame: &mut Frame, area: Rect) {
        let Some(ref budget) = self.budget_view else { return };
        let Some(category) = budget.selected_category() else { return };
        let category = category.to_string();
        let month = budget.selected_month().to_string();

        let next_schedule = budget.schedules.iter()
            .filter(|s| s.category == category)
            .min_by(|a, b| a.next_date.cmp(&b.next_date))
            .cloned();

        let target = budget.targets.iter()
            .find(|t| t.category_name == category)
            .cloned();

        let stats = calculate_category_stats(&self.all_transactions, &category, &self.archived_account_names, self.budget_start_date.as_deref());

        let layout = Layout::vertical([
            Constraint::Length(7),
            Constraint::Length(5),
            Constraint::Length(4),
            Constraint::Length(4),
            Constraint::Min(5),
        ]).split(area);

        self.render_category_stats(frame, layout[0], &category, &stats);
        self.render_category_sparkline(frame, layout[1], &stats);
        self.render_category_schedule(frame, layout[2], next_schedule.as_ref());
        self.render_category_target(frame, layout[3], target.as_ref());
        self.render_category_transactions(frame, layout[4], &month);
    }

    fn render_category_stats(&self, frame: &mut Frame, area: Rect, category: &str, stats: &crate::utils::CategoryStats) {
        let (display_name, title_style) = if category.is_empty() {
            ("Uncategorized", Style::new().bold().fg(Color::Red))
        } else {
            (category, Style::new().bold())
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(format!(" {} ", truncate(display_name, 30)))
            .title_style(title_style);

        let text = vec![
            Line::from(format!(" Avg (all):   {:>10.2}", stats.avg_all_time)),
            Line::from(format!(" Avg (12mo):  {:>10.2}", stats.avg_12_months)),
            Line::from(format!(" Avg (6mo):   {:>10.2}", stats.avg_6_months)),
            Line::from(format!(" Avg (3mo):   {:>10.2}", stats.avg_3_months)),
        ];

        frame.render_widget(Paragraph::new(text).block(block), area);
    }

    fn render_category_sparkline(&self, frame: &mut Frame, area: Rect, stats: &crate::utils::CategoryStats) {
        let inner_width = area.width.saturating_sub(2) as usize;

        let displayed_months: Vec<_> = stats.monthly_data
            .iter()
            .rev()
            .take(inner_width)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();

        let range_label = if let (Some(first), Some(last)) = (displayed_months.first(), displayed_months.last()) {
            format!(" {} → {} ", first.0, last.0)
        } else {
            String::new()
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Spending History ")
            .title_style(Style::new().bold())
            .title_bottom(Line::from(range_label).centered());

        let data: Vec<u64> = displayed_months
            .iter()
            .map(|(_, _, s)| (*s * Decimal::from(100)).to_u64().unwrap_or(0))
            .collect();

        let sparkline = Sparkline::default()
            .block(block)
            .data(&data)
            .style(Style::default().fg(Color::Red));

        frame.render_widget(sparkline, area);
    }

    fn render_category_schedule(&self, frame: &mut Frame, area: Rect, schedule: Option<&crate::models::ScheduledTransaction>) {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Next Scheduled ")
            .title_style(Style::new().bold());

        let desc_width = (area.width as usize).saturating_sub(25);

        let text = if let Some(s) = schedule {
            let amount_style = if s.amount < Decimal::ZERO {
                Style::new().fg(Color::Red)
            } else {
                Style::new().fg(Color::Green)
            };
            vec![
                Line::from(vec![
                    Span::raw(format!(" {}  ", s.next_date)),
                    Span::styled(format!("{:>8.2}", s.amount), amount_style),
                    Span::raw(format!("  {}", truncate(&s.description, desc_width))),
                ]),
            ]
        } else {
            vec![Line::from(" No scheduled transactions".fg(Color::DarkGray))]
        };

        frame.render_widget(Paragraph::new(text).block(block), area);
    }

    fn render_category_target(&self, frame: &mut Frame, area: Rect, target: Option<&crate::models::CategoryTarget>) {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Target ")
            .title_style(Style::new().bold());

        let text = if let Some(t) = target {
            let progress = if t.target_amount > Decimal::ZERO {
                (t.saved_amount / t.target_amount * Decimal::from(100)).round()
            } else {
                Decimal::ZERO
            };
            let progress_pct = progress.to_i32().unwrap_or(0).min(100).max(0) as usize;
            let bar_width = 20;
            let filled = (progress_pct * bar_width) / 100;
            let bar = format!("[{}{}]", "█".repeat(filled), "░".repeat(bar_width - filled));
            
            let progress_style = if progress_pct >= 100 {
                Style::new().fg(Color::Green)
            } else if progress_pct >= 50 {
                Style::new().fg(Color::Yellow)
            } else {
                Style::new().fg(Color::Red)
            };

            vec![
                Line::from(format!(" {} of {} by {}", t.saved_amount, t.target_amount, t.target_date)),
                Line::from(vec![
                    Span::raw(" "),
                    Span::styled(bar, progress_style),
                    Span::raw(format!(" {}%", progress_pct)),
                ]),
            ]
        } else {
            vec![Line::from(" No target set".fg(Color::DarkGray))]
        };

        frame.render_widget(Paragraph::new(text).block(block), area);
    }

    fn render_category_transactions(&mut self, frame: &mut Frame, area: Rect, month: &str) {
        let focused = self.focus == Focus::CategoryPanel;
        let border_color = if focused { Color::Yellow } else { Color::Cyan };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(border_color))
            .title(format!(" Transactions ({}) ", month))
            .title_style(Style::new().bold());

        let inner = block.inner(area);
        frame.render_widget(block, area);

        let visible_height = inner.height as usize;
        let transaction_count = self.category_panel_transactions().len();

        if focused && visible_height > 0 {
            if self.category_panel_selected < self.category_panel_scroll {
                self.category_panel_scroll = self.category_panel_selected;
            } else if self.category_panel_selected >= self.category_panel_scroll + visible_height {
                self.category_panel_scroll = self.category_panel_selected - visible_height + 1;
            }
        }

        let scroll = self.category_panel_scroll.min(transaction_count.saturating_sub(visible_height));

        let payee_width = (inner.width as usize).saturating_sub(20);

        let transactions = self.category_panel_transactions();
        let items: Vec<ListItem> = transactions
            .iter()
            .enumerate()
            .skip(scroll)
            .take(visible_height)
            .map(|(idx, t)| {
                let date = t.date.get(0..10).unwrap_or(&t.date);
                let amount_style = if t.amount < Decimal::ZERO {
                    Style::new().fg(Color::Red)
                } else {
                    Style::new().fg(Color::Green)
                };

                let is_selected = focused && idx == self.category_panel_selected;
                let line = Line::from(vec![
                    Span::raw(format!("{} ", date)),
                    Span::styled(format!("{:>8.2} ", t.amount), amount_style),
                    Span::raw(truncate(&t.description, payee_width)),
                ]);

                if is_selected {
                    ListItem::new(line).style(Style::new().bg(Color::DarkGray))
                } else {
                    ListItem::new(line)
                }
            })
            .collect();

        frame.render_widget(List::new(items), inner);
    }

    pub(crate) fn render_footer(&self, frame: &mut Frame, area: Rect) {
        let help_text = if !matches!(self.active_modal, ActiveModal::None) {
            match &self.active_modal {
                ActiveModal::CategoryPicker(m) => m.help_text(),
                ActiveModal::TextEditor(m) => m.help_text(),
                ActiveModal::BudgetEditor(m) => m.help_text(),
                ActiveModal::ScheduleEditor(m) => m.help_text(),
                ActiveModal::TransactionMatcher(m) => m.help_text(),
                ActiveModal::Reconciliation(m) => m.help_text(),
                ActiveModal::TargetEditor(m) => m.help_text(),
                ActiveModal::TransactionSearch(m) => m.help_text(),
                ActiveModal::CategorySearch(m) => m.help_text(),
                ActiveModal::SimilarTransactions(m) => m.help_text(),
                ActiveModal::Help(m) => m.help_text(),
                ActiveModal::Confirm(m) => m.help_text(),
                ActiveModal::BulkBudgetPicker(m) => m.help_text(),
                ActiveModal::CategoryDeletePicker(m) => m.help_text(),
                ActiveModal::AccountPicker(_) => " Type to search | Enter: reconcile | Esc: cancel",
                ActiveModal::None => "",
            }
        } else {
            match self.view_mode {
                ViewMode::Transactions => {
                    " /: search | s: similar | Space: clear | m: next month | R: reconcile | c: category | q: quit"
                }
                ViewMode::Budget => {
                    " /: search | Enter: details | b: budget | B: bulk | t: target | n: category | q: quit"
                }
                ViewMode::Schedule => {
                    " n: new | e: edit | x: delete | m: match | q: quit"
                }
                ViewMode::Settings => {
                    " Enter: edit | x: clear | q: quit"
                }
            }
        };
        Footer::render(frame, area, help_text);
    }

    pub(crate) fn render_modal(&mut self, frame: &mut Frame, area: Rect) {
        match &mut self.active_modal {
            ActiveModal::CategoryPicker(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TextEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::BudgetEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::ScheduleEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TransactionMatcher(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::Reconciliation(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TargetEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TransactionSearch(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::CategorySearch(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::SimilarTransactions(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::Help(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::Confirm(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::BulkBudgetPicker(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::CategoryDeletePicker(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::AccountPicker(picker) => {
                render_account_picker_popup(frame, area, picker);
            }
            ActiveModal::None => {}
        }
    }
}
