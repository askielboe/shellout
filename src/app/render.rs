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

    pub(crate) fn render_category_detail(&self, frame: &mut Frame, area: Rect) {
        let Some(ref budget) = self.budget_view else { return };
        let Some(category) = budget.selected_category() else { return };

        let stats = calculate_category_stats(&self.all_transactions, category, &self.archived_account_names);

        let layout = Layout::vertical([
            Constraint::Length(7),
            Constraint::Length(5),
            Constraint::Min(5),
        ]).split(area);

        self.render_category_stats(frame, layout[0], category, &stats);
        self.render_category_sparkline(frame, layout[1], &stats);
        self.render_category_transactions(frame, layout[2], category, budget.selected_month());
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
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Spending History ")
            .title_style(Style::new().bold());

        let data: Vec<u64> = stats.monthly_data
            .iter()
            .rev()
            .take(12)
            .rev()
            .map(|(_, _, s)| (*s * Decimal::from(100)).to_u64().unwrap_or(0))
            .collect();

        let sparkline = Sparkline::default()
            .block(block)
            .data(&data)
            .style(Style::default().fg(Color::Red));

        frame.render_widget(sparkline, area);
    }

    fn render_category_transactions(&self, frame: &mut Frame, area: Rect, category: &str, month: &str) {
        let transactions: Vec<_> = self.all_transactions
            .iter()
            .filter(|t| {
                !self.archived_account_names.contains(&t.account_name)
                    && t.display_category() == category
                    && t.date.get(0..7).unwrap_or("") == month
            })
            .collect();

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Cyan))
            .title(format!(" Transactions ({}) ", month))
            .title_style(Style::new().bold());

        let inner = block.inner(area);
        frame.render_widget(block, area);

        let visible_height = inner.height as usize;
        let scroll = self.category_panel_scroll.min(transactions.len().saturating_sub(visible_height));

        let items: Vec<ListItem> = transactions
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
                ListItem::new(Line::from(vec![
                    Span::raw(format!("{} ", date)),
                    Span::styled(format!("{:>8.2} ", t.amount), amount_style),
                    Span::raw(truncate(&t.description, 20)),
                ]))
            })
            .collect();

        frame.render_widget(List::new(items), inner);
    }

    pub(crate) fn render_footer(&self, frame: &mut Frame, area: Rect) {
        let help_text = if !matches!(self.active_modal, ActiveModal::None) {
            match &self.active_modal {
                ActiveModal::CategoryPicker(m) => m.help_text(),
                ActiveModal::HeaderEditor(m) => m.help_text(),
                ActiveModal::AllowanceEditor(m) => m.help_text(),
                ActiveModal::ScheduleEditor(m) => m.help_text(),
                ActiveModal::TransactionMatcher(m) => m.help_text(),
                ActiveModal::Reconciliation(m) => m.help_text(),
                ActiveModal::TargetEditor(m) => m.help_text(),
                ActiveModal::TransactionSearch(m) => m.help_text(),
                ActiveModal::Help(m) => m.help_text(),
                ActiveModal::AccountPicker(_) => " Type to search | ↑/↓: select | Enter: reconcile | Esc: cancel",
                ActiveModal::None => "",
            }
        } else {
            match self.view_mode {
                ViewMode::Transactions => {
                    " j/k: navigate | Ctrl+d/u: scroll | z: center | /: search | Space: clear | R: reconcile | c: category | q: quit"
                }
                ViewMode::Budget => {
                    " j/k: navigate | z: center | h/l: month | Enter: details | b: allowance | t: target | n: header | q: quit"
                }
                ViewMode::Schedule => {
                    " j/k: navigate | z: center | n: new | e: edit | x: delete | m: match | q: quit"
                }
            }
        };
        Footer::render(frame, area, help_text);
    }

    pub(crate) fn render_modal(&mut self, frame: &mut Frame, area: Rect) {
        match &mut self.active_modal {
            ActiveModal::CategoryPicker(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::HeaderEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::AllowanceEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::ScheduleEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TransactionMatcher(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::Reconciliation(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TargetEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TransactionSearch(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::Help(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::AccountPicker(picker) => {
                render_account_picker_popup(frame, area, picker);
            }
            ActiveModal::None => {}
        }
    }
}
