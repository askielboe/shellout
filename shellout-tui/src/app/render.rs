use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Sparkline},
};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use crate::components::{CategorySum, Component, Footer, calculate_cleared_accounts};
use crate::filter::FilterState;
use crate::modals::Modal;
use crate::models::{Recurrence, ScheduledTransaction, Transaction};
use crate::utils::{calculate_category_stats, calculate_header_stats, truncate};

use super::{ActiveModal, App, Focus, ViewMode, create_temp_state, dummy_state};

/// Renders a filter input box at the bottom and returns the remaining area for content.
/// Returns the original area if filter should not be shown.
fn render_filter_box(frame: &mut Frame, filter: &FilterState, area: Rect) -> Rect {
    if !filter.should_show() {
        return area;
    }
    // Content first, filter box at bottom
    let layout = Layout::vertical([Constraint::Min(0), Constraint::Length(3)]).split(area);
    let filter_text = filter.query();
    let border_style = if filter.is_editing() {
        Style::new().fg(Color::Yellow)
    } else {
        Style::new().fg(Color::DarkGray)
    };
    let filter_widget = Paragraph::new(filter_text)
        .style(Style::new().fg(Color::Yellow))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(border_style)
                .title(" Filter ")
                .title_style(Style::new().bold().fg(Color::Yellow)),
        );
    frame.render_widget(filter_widget, layout[1]);
    // Only show cursor when editing
    if filter.is_editing() {
        let cursor_x = layout[1].x + 1 + filter.input.cursor_display_offset() as u16;
        let cursor_y = layout[1].y + 1;
        frame.set_cursor_position((cursor_x, cursor_y));
    }
    layout[0]
}

fn advance_schedule_to_month(
    schedule: &ScheduledTransaction,
    target_month: &str,
) -> Option<ScheduledTransaction> {
    let schedule_month = schedule.next_date.get(0..7)?;
    if schedule_month >= target_month {
        return Some(schedule.clone());
    }

    if schedule.recurrence == Recurrence::Once {
        return None;
    }

    let mut advanced = schedule.clone();
    loop {
        let current_month = advanced.next_date.get(0..7)?;
        if current_month >= target_month {
            return Some(advanced);
        }
        advanced.next_date = advanced
            .recurrence
            .calculate_next_date(&advanced.next_date)?;
    }
}

impl App {
    pub(crate) fn render_account_panel(&mut self, frame: &mut Frame, area: Rect) {
        self.component_areas.account_panel = Some(area);
        let account_names: Vec<String> = self
            .account_panel
            .active_accounts
            .iter()
            .map(|a| a.name.clone())
            .collect();
        self.account_panel.cleared_accounts = calculate_cleared_accounts(
            &self.all_transactions,
            &account_names,
            self.budget_start_date.as_deref(),
        );
        self.account_panel
            .render(frame, area, &dummy_state(), self.focus == Focus::Accounts);
    }

    pub(crate) fn render_transactions(&mut self, frame: &mut Frame, area: Rect) {
        self.component_areas.main_view = Some(area);
        let state = create_temp_state(&self.all_transactions, &self.filtered_indices);
        self.transactions_view.budget_start_date = self.budget_start_date.clone();

        let content_area = render_filter_box(frame, &self.transaction_filter, area);
        self.transactions_view
            .render(frame, content_area, &state, self.focus == Focus::Main);
    }

    pub(crate) fn render_budget(&mut self, frame: &mut Frame, area: Rect) {
        self.component_areas.main_view = Some(area);
        if let Some(ref mut budget) = self.budget_view {
            let content_area = render_filter_box(frame, &budget.filter, area);
            budget.render(
                frame,
                content_area,
                &dummy_state(),
                self.focus == Focus::Main,
            );
        }
    }

    pub(crate) fn render_schedule(&mut self, frame: &mut Frame, area: Rect) {
        self.component_areas.main_view = Some(area);
        if let Some(ref mut schedule) = self.schedule_view {
            let content_area = render_filter_box(frame, &schedule.filter, area);
            schedule.render(
                frame,
                content_area,
                &dummy_state(),
                self.focus == Focus::Main,
            );
        }
    }

    pub(crate) fn render_settings(&mut self, frame: &mut Frame, area: Rect) {
        self.component_areas.main_view = Some(area);
        if let Some(ref mut settings) = self.settings_view {
            settings.render(frame, area, &dummy_state(), self.focus == Focus::Main);
        }
    }

    pub(crate) fn render_category_detail(&mut self, frame: &mut Frame, area: Rect) {
        self.component_areas.category_panel = Some(area);
        let focused = self.focus == Focus::CategoryPanel;
        let Some(ref budget) = self.budget_view else {
            return;
        };

        // Check if a category or header is selected
        let (display_name, is_header, categories) = if let Some(cat) = budget.selected_category() {
            (cat.to_string(), false, vec![cat.to_string()])
        } else if let Some(header) = budget.selected_header() {
            let cats = budget.categories_under_header(header);
            if cats.is_empty() {
                return;
            }
            (header.to_string(), true, cats)
        } else {
            return;
        };

        let month = budget.selected_month().to_string();

        // Calculate stats - either for single category or aggregated for header
        let stats = if is_header {
            calculate_header_stats(
                &self.all_transactions,
                &categories,
                &self.archived_account_names,
                self.budget_start_date.as_deref(),
            )
        } else {
            calculate_category_stats(
                &self.all_transactions,
                &categories[0],
                &self.archived_account_names,
                self.budget_start_date.as_deref(),
            )
        };

        // Get schedules for all categories under the header (or single category)
        let mut category_schedules: Vec<_> = budget
            .schedules
            .iter()
            .filter(|s| categories.contains(&s.category))
            .filter_map(|s| advance_schedule_to_month(s, &month))
            .collect();
        category_schedules.sort_by(|a, b| a.next_date.cmp(&b.next_date));

        // Get target - only for single category, not for headers
        let target = if is_header {
            None
        } else {
            budget
                .targets
                .iter()
                .find(|t| t.category_name == categories[0])
                .cloned()
        };

        // Get category sum - either single or aggregated
        let category_sum = if is_header {
            budget.selected_header_sum()
        } else {
            budget.selected_category_sum().cloned()
        };

        let scheduled_height = if category_schedules.is_empty() {
            4
        } else {
            (category_schedules.len() + 2).min(10) as u16
        };

        let layout = Layout::vertical([
            Constraint::Length(7),
            Constraint::Length(5),
            Constraint::Length(scheduled_height),
            Constraint::Length(4),
            Constraint::Length(6),
            Constraint::Min(5),
        ])
        .split(area);

        self.render_category_stats(frame, layout[0], &display_name, &stats, focused);
        self.render_category_sparkline(frame, layout[1], &stats, focused);
        self.render_category_schedules(frame, layout[2], &category_schedules, &month, focused);
        self.render_category_target(frame, layout[3], target.as_ref(), focused);
        self.render_category_obligations(frame, layout[4], category_sum.as_ref(), focused);
        if is_header {
            self.render_header_categories(frame, layout[5], &categories, &month, focused);
        } else {
            self.render_category_transactions(frame, layout[5], &month);
        }
    }

    fn render_category_stats(
        &self,
        frame: &mut Frame,
        area: Rect,
        category: &str,
        stats: &crate::utils::CategoryStats,
        focused: bool,
    ) {
        let (display_name, title_style) = if category.is_empty() {
            ("Uncategorized", Style::new().bold().fg(Color::Red))
        } else {
            (category, Style::new().bold())
        };

        let border_type = if focused {
            BorderType::Double
        } else {
            BorderType::Plain
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(border_type)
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

    fn render_category_sparkline(
        &self,
        frame: &mut Frame,
        area: Rect,
        stats: &crate::utils::CategoryStats,
        focused: bool,
    ) {
        let inner_width = area.width.saturating_sub(2) as usize;

        let displayed_months: Vec<_> = stats
            .monthly_data
            .iter()
            .rev()
            .take(inner_width)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();

        let range_label = if let (Some(first), Some(last)) =
            (displayed_months.first(), displayed_months.last())
        {
            format!(" {} → {} ", first.month, last.month)
        } else {
            String::new()
        };

        let border_type = if focused {
            BorderType::Double
        } else {
            BorderType::Plain
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(border_type)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Spending History ")
            .title_style(Style::new().bold())
            .title_bottom(Line::from(range_label).centered());

        let data: Vec<u64> = displayed_months
            .iter()
            .map(|dp| (dp.spending * Decimal::from(100)).to_u64().unwrap_or(0))
            .collect();

        let sparkline = Sparkline::default()
            .block(block)
            .data(&data)
            .style(Style::default().fg(Color::Red));

        frame.render_widget(sparkline, area);
    }

    fn render_category_target(
        &self,
        frame: &mut Frame,
        area: Rect,
        target: Option<&crate::models::CategoryTarget>,
        focused: bool,
    ) {
        let border_type = if focused {
            BorderType::Double
        } else {
            BorderType::Plain
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(border_type)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Target ")
            .title_style(Style::new().bold());

        let text = if let Some(t) = target {
            if let Some(recurrence) = t.recurrence {
                // Recurring target display
                let recurrence_text = recurrence.display();
                let end_date_text = if t.target_date.is_empty() {
                    String::new()
                } else {
                    format!(" until {}", t.target_date)
                };

                let monthly_amount = t.target_amount * recurrence.occurrences_per_month();

                vec![
                    Line::from(format!(
                        " {} {}{}",
                        t.target_amount, recurrence_text, end_date_text
                    )),
                    Line::from(vec![
                        Span::raw(" "),
                        Span::styled(
                            format!("≈ {:.2}/month", monthly_amount),
                            Style::new().fg(Color::Cyan),
                        ),
                    ]),
                ]
            } else {
                // One-time target display (existing behavior)
                let progress = if t.target_amount > Decimal::ZERO {
                    (t.saved_amount / t.target_amount * Decimal::from(100)).round()
                } else {
                    Decimal::ZERO
                };
                let progress_pct = progress.to_i32().unwrap_or(0).clamp(0, 100) as usize;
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
                    Line::from(format!(
                        " {} of {} by {}",
                        t.saved_amount, t.target_amount, t.target_date
                    )),
                    Line::from(vec![
                        Span::raw(" "),
                        Span::styled(bar, progress_style),
                        Span::raw(format!(" {}%", progress_pct)),
                    ]),
                ]
            }
        } else {
            vec![Line::from(" No target set".fg(Color::DarkGray))]
        };

        frame.render_widget(Paragraph::new(text).block(block), area);
    }

    fn render_category_obligations(
        &self,
        frame: &mut Frame,
        area: Rect,
        category_sum: Option<&CategorySum>,
        focused: bool,
    ) {
        let border_type = if focused {
            BorderType::Double
        } else {
            BorderType::Plain
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(border_type)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Obligations Breakdown ")
            .title_style(Style::new().bold());

        let text = if let Some(cs) = category_sum {
            vec![
                Line::from(format!(" Balance:       {:>10.2}", cs.balance())),
                Line::from(format!(" Sched. Due:    {:>10.2}", cs.scheduled_due)),
                Line::from(format!(
                    " Sched. Saving: {:>10.2}",
                    cs.scheduled_savings_needed
                )),
                Line::from(format!(" Target:        {:>10.2}", cs.target_needed)),
                Line::from(format!(" Obligations:   {:>10.2}", cs.obligations())),
                Line::from(format!(" Needed:        {:>10.2}", cs.needed())),
                Line::from(format!(" Available:     {:>10.2}", cs.available())),
            ]
        } else {
            vec![Line::from(" No data".fg(Color::DarkGray))]
        };

        frame.render_widget(Paragraph::new(text).block(block), area);
    }

    fn render_category_schedules(
        &self,
        frame: &mut Frame,
        area: Rect,
        schedules: &[ScheduledTransaction],
        selected_month: &str,
        focused: bool,
    ) {
        let border_type = if focused {
            BorderType::Double
        } else {
            BorderType::Plain
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(border_type)
            .border_style(Style::new().fg(Color::Cyan))
            .title(" Scheduled ")
            .title_style(Style::new().bold());

        let desc_width = (area.width as usize).saturating_sub(25);

        let text: Vec<Line> = if schedules.is_empty() {
            vec![Line::from(" No scheduled transactions".fg(Color::DarkGray))]
        } else {
            schedules
                .iter()
                .map(|s| {
                    let schedule_month = s.next_date.get(0..7).unwrap_or("");
                    let is_future = schedule_month > selected_month;

                    let date_style = if is_future {
                        Style::new().fg(Color::Rgb(140, 110, 170))
                    } else {
                        Style::new()
                    };
                    let amount_style = if s.amount < Decimal::ZERO {
                        Style::new().fg(Color::Red)
                    } else {
                        Style::new().fg(Color::Green)
                    };
                    Line::from(vec![
                        Span::styled(format!(" {}  ", s.next_date), date_style),
                        Span::styled(format!("{:>8.2}", s.amount), amount_style),
                        Span::raw(format!("  {}", truncate(&s.description, desc_width))),
                    ])
                })
                .collect()
        };

        frame.render_widget(Paragraph::new(text).block(block), area);
    }

    fn render_category_transactions(&mut self, frame: &mut Frame, area: Rect, month: &str) {
        let focused = self.focus == Focus::CategoryPanel;

        let transactions: Vec<Transaction> = self
            .category_panel_transactions()
            .iter()
            .map(|t| (*t).clone())
            .collect();

        let count = transactions.len();
        let indices: Vec<usize> = (0..count).collect();

        self.category_panel_view.update_count(count);
        self.category_panel_view
            .set_title(format!("Transactions ({})", month));
        self.category_panel_view.budget_start_date = self.budget_start_date.clone();
        self.category_panel_view.current_month = Some(month.to_string());

        let state = create_temp_state(&transactions, &indices);
        self.category_panel_view
            .render(frame, area, &state, focused);
    }

    fn render_header_categories(
        &self,
        frame: &mut Frame,
        area: Rect,
        categories: &[String],
        month: &str,
        focused: bool,
    ) {
        let border_type = if focused {
            BorderType::Double
        } else {
            BorderType::Plain
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(border_type)
            .border_style(Style::new().fg(Color::Cyan))
            .title(format!(" Categories ({}) ", month))
            .title_style(Style::new().bold());

        // Get category sums for display
        let budget = self.budget_view.as_ref();
        let category_sums: Vec<_> = budget
            .map(|b| {
                categories
                    .iter()
                    .filter_map(|cat| {
                        b.all_category_sums
                            .iter()
                            .find(|cs| &cs.category == cat)
                            .map(|cs| (cat.as_str(), cs))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let text: Vec<Line> = if category_sums.is_empty() {
            vec![Line::from(" No categories".fg(Color::DarkGray))]
        } else {
            let name_width = area.width.saturating_sub(25) as usize;
            category_sums
                .iter()
                .map(|(name, cs)| {
                    let activity = cs.net();
                    let activity_style = if activity < Decimal::ZERO {
                        Style::new().fg(Color::Red)
                    } else if activity > Decimal::ZERO {
                        Style::new().fg(Color::Green)
                    } else {
                        Style::new()
                    };
                    let available = cs.available();
                    let available_style = if available < Decimal::ZERO {
                        Style::new().fg(Color::Red)
                    } else if available > Decimal::ZERO {
                        Style::new().fg(Color::Green)
                    } else {
                        Style::new()
                    };

                    Line::from(vec![
                        Span::raw(format!(
                            " {:<width$}",
                            truncate(name, name_width),
                            width = name_width
                        )),
                        Span::styled(format!("{:>9.2}", activity), activity_style),
                        Span::raw(" "),
                        Span::styled(format!("{:>9.2}", available), available_style),
                    ])
                })
                .collect()
        };

        frame.render_widget(Paragraph::new(text).block(block), area);
    }

    pub(crate) fn render_footer(&self, frame: &mut Frame, area: Rect) {
        let help_text = if !matches!(self.active_modal, ActiveModal::None) {
            match &self.active_modal {
                ActiveModal::CategoryPicker(m) => m.help_text(),
                ActiveModal::TextEditor(m) => m.help_text(),
                ActiveModal::BudgetEditor(m) => m.help_text(),
                ActiveModal::ScheduleEditor(m) => m.help_text(),
                ActiveModal::TransactionMatcher(m) => m.help_text(),
                ActiveModal::TargetEditor(m) => m.help_text(),
                ActiveModal::SimilarTransactions(m) => m.help_text(),
                ActiveModal::ScrollableText(m) => m.help_text(),
                ActiveModal::Confirm(m) => m.help_text(),
                ActiveModal::BulkBudgetPicker(m) => m.help_text(),
                ActiveModal::CategoryDeletePicker(m) => m.help_text(),
                ActiveModal::None => "",
            }
        } else if self.focus == Focus::Accounts {
            " j/k: navigate | J/K: reorder | A: archive | Enter: select | ^Q: quit"
        } else {
            match self.view_mode {
                ViewMode::Transactions => {
                    " /: filter | s: similar | S: schedule | Space: approve | m: next | c: category | r: rename | ^Q: quit"
                }
                ViewMode::Budget => {
                    " F1: help | /: filter | Enter: details | Space: approve | b: budget | B: bulk | t: target | ^Q: quit"
                }
                ViewMode::Schedule => {
                    " /: filter | n: new | e: edit | x: delete | m: match | ^Q: quit"
                }
                ViewMode::Settings => " Enter: edit | x: clear | ^Q: quit",
            }
        };
        let sync_status = Some(&self.import_state.status);
        let status_message = match &self.status_message {
            crate::status::StatusMessage::None => None,
            msg => Some(msg),
        };
        Footer::render_with_sync(
            frame,
            area,
            help_text,
            sync_status,
            self.notification_queue.visible(),
            status_message,
            self.transaction_suggestion_hint(),
        );
    }

    /// The footer hint listing the selected uncategorized row's top-3 category
    /// suggestions (`Suggest  [1] … [2] … [3] …`), or `None` when not applicable.
    /// Reads the same worker-filled cache the inline ghost and the `1/2/3` approve
    /// handler use, so all three stay consistent.
    pub(crate) fn transaction_suggestion_hint(&self) -> Option<Line<'static>> {
        if self.view_mode != ViewMode::Transactions || self.focus != Focus::Main {
            return None;
        }
        let tx = self.selected_transaction()?;
        if !tx.display_category().is_empty() {
            return None;
        }
        let cats = self.transactions_view.cached_suggestion(&tx.id)?;
        if cats.is_empty() {
            return None;
        }
        let mut spans = vec![Span::styled(" Suggest  ", Style::new().fg(Color::Gray))];
        for (i, c) in cats.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw("  "));
            }
            spans.push(Span::styled(
                format!("[{}] ", i + 1),
                Style::new().fg(Color::Cyan),
            ));
            spans.push(Span::styled(c.clone(), Style::new().fg(Color::Gray)));
        }
        spans.push(Span::styled(
            "   · c: more",
            Style::new().fg(Color::DarkGray),
        ));
        Some(Line::from(spans))
    }

    pub(crate) fn render_modal(&mut self, frame: &mut Frame, area: Rect) {
        match &mut self.active_modal {
            ActiveModal::CategoryPicker(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TextEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::BudgetEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::ScheduleEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TransactionMatcher(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::TargetEditor(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::SimilarTransactions(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::ScrollableText(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::Confirm(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::BulkBudgetPicker(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::CategoryDeletePicker(modal) => modal.render(frame, area, &dummy_state()),
            ActiveModal::None => {}
        }
    }
}
