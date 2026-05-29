use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    widgets::{Block, BorderType, Borders, Cell, Row, Scrollbar, ScrollbarOrientation, Table},
};
use rust_decimal::Decimal;
use unicode_width::UnicodeWidthStr;

use crate::filter::FilterState;
use crate::models::ScheduledTransaction;
use crate::navigation::{ListNavigable, TableNavigator};
use crate::recurring::RecurringSuggestion;
use crate::state::AppState;
use crate::utils::truncate;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum ScheduleSection {
    #[default]
    Schedules,
    Suggestions,
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum ScheduleSortColumn {
    #[default]
    NextDate,
    Payee,
    Category,
    Amount,
    Recurrence,
}

impl ScheduleSortColumn {
    pub fn next(&self) -> Self {
        match self {
            Self::NextDate => Self::Payee,
            Self::Payee => Self::Category,
            Self::Category => Self::Amount,
            Self::Amount => Self::Recurrence,
            Self::Recurrence => Self::NextDate,
        }
    }
}

pub struct ScheduleView {
    pub schedules: Vec<ScheduledTransaction>,
    pub suggestions: Vec<RecurringSuggestion>,
    pub ignored_suggestions: Vec<RecurringSuggestion>,
    nav: TableNavigator,
    suggestions_nav: TableNavigator,
    pub section: ScheduleSection,
    pub sort_column: ScheduleSortColumn,
    pub sort_ascending: bool,
    pub filter: FilterState,
    filtered_indices: Vec<usize>,
}

impl ScheduleView {
    pub fn new(schedules: Vec<ScheduledTransaction>) -> Self {
        let len = schedules.len();
        let mut view = Self {
            schedules,
            suggestions: Vec::new(),
            ignored_suggestions: Vec::new(),
            nav: TableNavigator::new(len),
            suggestions_nav: TableNavigator::new(0),
            section: ScheduleSection::Schedules,
            sort_column: ScheduleSortColumn::NextDate,
            sort_ascending: true,
            filter: FilterState::new(),
            filtered_indices: (0..len).collect(),
        };
        view.apply_sort();
        view
    }

    pub fn cycle_sort(&mut self, column: ScheduleSortColumn) {
        if self.sort_column == column {
            self.sort_ascending = !self.sort_ascending;
        } else {
            self.sort_column = column;
            self.sort_ascending = matches!(
                column,
                ScheduleSortColumn::NextDate
                    | ScheduleSortColumn::Payee
                    | ScheduleSortColumn::Category
            );
        }
        self.apply_sort();
    }

    fn apply_sort(&mut self) {
        let sort_ascending = self.sort_ascending;
        let sort_column = self.sort_column;

        self.schedules.sort_by(|a, b| {
            let cmp = match sort_column {
                ScheduleSortColumn::NextDate => a.next_date.cmp(&b.next_date),
                ScheduleSortColumn::Payee => a
                    .description
                    .to_lowercase()
                    .cmp(&b.description.to_lowercase()),
                ScheduleSortColumn::Category => {
                    a.category.to_lowercase().cmp(&b.category.to_lowercase())
                }
                ScheduleSortColumn::Amount => a.amount.cmp(&b.amount),
                ScheduleSortColumn::Recurrence => {
                    a.recurrence.display().cmp(&b.recurrence.display())
                }
            };

            if sort_ascending { cmp } else { cmp.reverse() }
        });
    }

    pub fn monthly_sum(&self) -> Decimal {
        self.schedules
            .iter()
            .map(|s| s.amount * s.recurrence.occurrences_per_month())
            .sum()
    }

    pub fn set_suggestions(
        &mut self,
        suggestions: Vec<RecurringSuggestion>,
        ignored: Vec<RecurringSuggestion>,
    ) {
        self.suggestions = suggestions;
        self.ignored_suggestions = ignored;
        let total = self.suggestions.len()
            + if self.ignored_suggestions.is_empty() {
                0
            } else {
                1 + self.ignored_suggestions.len()
            };
        self.suggestions_nav.update_len(total);
        if !self.suggestions.is_empty() && self.suggestions_nav.selected().is_none() {
            self.suggestions_nav.select(Some(0));
        }
    }

    fn total_suggestion_rows(&self) -> usize {
        self.suggestions.len()
            + if self.ignored_suggestions.is_empty() {
                0
            } else {
                1 + self.ignored_suggestions.len()
            }
    }

    fn suggestion_at_index(&self, index: usize) -> Option<(&RecurringSuggestion, bool)> {
        if index < self.suggestions.len() {
            self.suggestions.get(index).map(|s| (s, false))
        } else if !self.ignored_suggestions.is_empty() && index > self.suggestions.len() {
            let ignored_index = index - self.suggestions.len() - 1;
            self.ignored_suggestions
                .get(ignored_index)
                .map(|s| (s, true))
        } else {
            None
        }
    }

    pub fn next(&mut self) {
        match self.section {
            ScheduleSection::Schedules => {
                self.nav.next();
            }
            ScheduleSection::Suggestions => {
                self.suggestions_nav.next();
            }
        }
    }

    pub fn previous(&mut self) {
        match self.section {
            ScheduleSection::Schedules => {
                self.nav.previous();
            }
            ScheduleSection::Suggestions => {
                self.suggestions_nav.previous();
            }
        }
    }

    pub fn toggle_section(&mut self) {
        let has_suggestions = self.total_suggestion_rows() > 0;
        match self.section {
            ScheduleSection::Schedules => {
                if has_suggestions {
                    self.section = ScheduleSection::Suggestions;
                    if self.suggestions_nav.selected().is_none() {
                        self.suggestions_nav.select(Some(0));
                    }
                }
            }
            ScheduleSection::Suggestions => {
                if !self.schedules.is_empty() {
                    self.section = ScheduleSection::Schedules;
                    if self.nav.selected().is_none() {
                        self.nav.select(Some(0));
                    }
                }
            }
        }
    }

    pub fn selected(&self) -> Option<&ScheduledTransaction> {
        if self.section == ScheduleSection::Schedules {
            self.nav.selected().and_then(|i| self.schedules.get(i))
        } else {
            None
        }
    }

    pub fn selected_suggestion(&self) -> Option<&RecurringSuggestion> {
        if self.section == ScheduleSection::Suggestions {
            self.suggestions_nav
                .selected()
                .and_then(|i| self.suggestion_at_index(i).map(|(s, _)| s))
        } else {
            None
        }
    }

    pub fn delete_selected(&mut self) -> Option<String> {
        if self.section != ScheduleSection::Schedules {
            return None;
        }

        let selected = self.nav.selected()?;
        if selected >= self.schedules.len() {
            return None;
        }

        let removed = self.schedules.remove(selected);
        let len = self.schedules.len();
        self.nav.update_len(len);

        if !self.schedules.is_empty() {
            let new_selection = selected.min(len - 1);
            self.nav.select(Some(new_selection));
        }

        Some(removed.id)
    }

    pub fn ignore_selected_suggestion(&mut self) -> Option<String> {
        if self.section != ScheduleSection::Suggestions {
            return None;
        }

        let selected = self.suggestions_nav.selected()?;
        if selected >= self.suggestions.len() {
            return None;
        }

        let removed = self.suggestions.remove(selected);
        let id = removed.id.clone();
        self.ignored_suggestions.push(removed);

        let total = self.total_suggestion_rows();
        self.suggestions_nav.update_len(total);

        if self.suggestions.is_empty() && self.ignored_suggestions.is_empty() {
            self.section = ScheduleSection::Schedules;
            if !self.schedules.is_empty() {
                self.nav
                    .select(Some(self.schedules.len().saturating_sub(1)));
            }
        } else {
            let new_selection = selected.min(total.saturating_sub(1));
            self.suggestions_nav.select(Some(new_selection));
        }

        Some(id)
    }

    pub fn refresh(&mut self, schedules: Vec<ScheduledTransaction>) {
        let selected = self.nav.selected().unwrap_or(0);
        self.schedules = schedules;
        self.apply_sort();
        let len = self.schedules.len();
        self.nav.update_len(len);

        if !self.schedules.is_empty() {
            let new_selection = selected.min(len - 1);
            self.nav.select(Some(new_selection));
        }
    }

    /// Updates the filtered indices based on the current filter query.
    pub fn update_filter(&mut self) {
        // Remember current selection before updating
        let current_selection = self.nav.selected();

        if self.filter.has_filter() {
            self.filtered_indices = self.filter.filter_indices(&self.schedules, |s| {
                format!("{} {}", s.description, s.category)
            });
        } else {
            self.filtered_indices = (0..self.schedules.len()).collect();
        }

        // Preserve selection if the item is still visible, otherwise select first item
        let selection_visible =
            current_selection.is_some_and(|sel| self.filtered_indices.contains(&sel));
        if !selection_visible && let Some(&first_idx) = self.filtered_indices.first() {
            self.nav.select(Some(first_idx));
        }
    }

    pub fn add(&mut self, schedule: ScheduledTransaction) {
        let new_id = schedule.id.clone();
        self.schedules.push(schedule);
        self.apply_sort();
        self.nav.update_len(self.schedules.len());
        let insert_pos = self
            .schedules
            .iter()
            .position(|s| s.id == new_id)
            .unwrap_or(0);
        self.nav.select(Some(insert_pos));
        self.section = ScheduleSection::Schedules;
    }

    pub fn center(&mut self) {
        match self.section {
            ScheduleSection::Schedules => self.nav.center(20),
            ScheduleSection::Suggestions => self.suggestions_nav.center(20),
        }
    }

    pub fn page_down(&mut self, page_size: usize) {
        match self.section {
            ScheduleSection::Schedules => self.nav.page_down(page_size),
            ScheduleSection::Suggestions => self.suggestions_nav.page_down(page_size),
        }
    }

    pub fn page_up(&mut self, page_size: usize) {
        match self.section {
            ScheduleSection::Schedules => self.nav.page_up(page_size),
            ScheduleSection::Suggestions => self.suggestions_nav.page_up(page_size),
        }
    }

    pub fn home(&mut self) {
        self.section = ScheduleSection::Schedules;
        self.nav.home();
    }

    pub fn end(&mut self) {
        if self.total_suggestion_rows() > 0 {
            self.section = ScheduleSection::Suggestions;
            self.suggestions_nav.end();
        } else {
            self.section = ScheduleSection::Schedules;
            self.nav.end();
        }
    }

    pub fn selected_schedule_index(&self) -> Option<usize> {
        self.nav.selected()
    }

    pub fn schedule_offset(&self) -> usize {
        self.nav.table_state.offset()
    }

    pub fn selected_suggestion_index(&self) -> Option<usize> {
        self.suggestions_nav.selected()
    }

    pub fn suggestion_offset(&self) -> usize {
        self.suggestions_nav.table_state.offset()
    }

    pub fn restore_state(
        &mut self,
        section: ScheduleSection,
        schedule_selected: Option<usize>,
        schedule_offset: usize,
        suggestions_selected: Option<usize>,
        suggestions_offset: usize,
    ) {
        self.section = section;
        self.nav.select(schedule_selected);
        *self.nav.table_state.offset_mut() = schedule_offset;
        self.suggestions_nav.select(suggestions_selected);
        *self.suggestions_nav.table_state.offset_mut() = suggestions_offset;
    }

    pub fn handle_mouse_scroll(&mut self, delta: i16) {
        match self.section {
            ScheduleSection::Schedules => self.nav.scroll_viewport(delta),
            ScheduleSection::Suggestions => self.suggestions_nav.scroll_viewport(delta),
        }
    }

    pub fn handle_mouse_click(&mut self, row: u16, area: Rect) -> bool {
        let total_rows = self.total_suggestion_rows();
        let has_suggestions = total_rows > 0;
        let suggestions_height = if has_suggestions {
            (total_rows as u16 + 3).min(area.height / 3).max(5)
        } else {
            0
        };

        let schedule_area_height = area.height.saturating_sub(suggestions_height);
        let schedule_area_end = area.y + schedule_area_height;

        let header_offset = 2;
        if row < schedule_area_end {
            let content_start = area.y + header_offset;
            if row < content_start {
                return false;
            }
            let relative_row = (row - content_start) as usize;
            let scroll_offset = self.nav.offset();
            let clicked_index = scroll_offset + relative_row;

            if clicked_index < self.schedules.len() {
                self.section = ScheduleSection::Schedules;
                self.nav.select(Some(clicked_index));
                return true;
            }
        } else if has_suggestions {
            let suggestions_start = schedule_area_end + header_offset;
            if row < suggestions_start {
                return false;
            }
            let relative_row = (row - suggestions_start) as usize;
            let scroll_offset = self.suggestions_nav.offset();
            let clicked_index = scroll_offset + relative_row;

            if clicked_index < total_rows {
                self.section = ScheduleSection::Suggestions;
                self.suggestions_nav.select(Some(clicked_index));
                return true;
            }
        }
        false
    }
}

impl ListNavigable for ScheduleView {
    fn navigate_down(&mut self) {
        self.next();
    }

    fn navigate_up(&mut self) {
        self.previous();
    }

    fn page_down(&mut self, page_size: usize) {
        self.page_down(page_size);
    }

    fn page_up(&mut self, page_size: usize) {
        self.page_up(page_size);
    }

    fn home(&mut self) {
        self.home();
    }

    fn end(&mut self) {
        self.end();
    }

    fn center(&mut self) {
        self.center();
    }
}

/// Compute `(max_payee, max_category, max_recurrence)` column widths for the
/// schedule and suggestions tables, seeded with the shared minimum widths
/// (5 / 8 / 10) and maxed against the per-row widths returned by `extract`.
fn max_schedule_column_widths<T, I, F>(items: I, mut extract: F) -> (u16, u16, u16)
where
    I: IntoIterator<Item = T>,
    F: FnMut(T) -> (u16, u16, u16),
{
    let mut max_p = 5_u16;
    let mut max_c = 8_u16;
    let mut max_r = 10_u16;
    for item in items {
        let (p, c, r) = extract(item);
        max_p = max_p.max(p);
        max_c = max_c.max(c);
        max_r = max_r.max(r);
    }
    (max_p, max_c, max_r)
}

impl super::Component for ScheduleView {
    fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState, focused: bool) {
        let total_rows = self.total_suggestion_rows();
        let has_suggestions = total_rows > 0;
        let suggestions_height = if has_suggestions {
            (total_rows as u16 + 3).min(area.height / 3).max(5)
        } else {
            0
        };

        let layout = if has_suggestions {
            Layout::vertical([Constraint::Min(5), Constraint::Length(suggestions_height)])
                .split(area)
        } else {
            Layout::vertical([Constraint::Min(5)]).split(area)
        };

        let schedule_area = layout[0];
        let viewport_height = schedule_area.height.saturating_sub(3) as usize;
        self.nav.set_viewport_height(viewport_height);

        let (border_style, border_type) = if focused && self.section == ScheduleSection::Schedules {
            (Style::new().fg(Color::Cyan), BorderType::Double)
        } else {
            (Style::new().fg(Color::DarkGray), BorderType::Plain)
        };

        let today = chrono::Local::now().format("%Y-%m-%d").to_string();

        let sort_indicator = if self.sort_ascending { " ▲" } else { " ▼" };
        let header_with_sort = |name: &str, col: ScheduleSortColumn| -> String {
            if self.sort_column == col {
                format!("{}{}", name, sort_indicator)
            } else {
                name.to_string()
            }
        };

        let header = Row::new(vec![
            Cell::from(header_with_sort("Next Date", ScheduleSortColumn::NextDate)),
            Cell::from(header_with_sort("Payee", ScheduleSortColumn::Payee)),
            Cell::from(header_with_sort("Category", ScheduleSortColumn::Category)),
            Cell::from(format!(
                "{:>10}",
                header_with_sort("Amount", ScheduleSortColumn::Amount)
            )),
            Cell::from(header_with_sort(
                "Recurrence",
                ScheduleSortColumn::Recurrence,
            )),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let (max_payee, max_category, max_recurrence) =
            max_schedule_column_widths(&self.schedules, |s| {
                (
                    s.description.width() as u16,
                    s.category.width() as u16,
                    s.recurrence.display().width() as u16,
                )
            });

        let rows: Vec<Row> = self
            .schedules
            .iter()
            .map(|s| {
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
                    Cell::from(s.description.clone()),
                    Cell::from(s.category.clone()),
                    Cell::from(format!("{:>10.2} {}", s.amount, s.currency)).style(amount_style),
                    Cell::from(s.recurrence.display()),
                ])
            })
            .collect();

        let footer = if !self.schedules.is_empty() {
            let monthly_sum = self.monthly_sum();
            let currency = self
                .schedules
                .first()
                .map(|s| s.currency.as_str())
                .unwrap_or("");
            let sum_style = if monthly_sum < Decimal::ZERO {
                Style::new().fg(Color::Red).bold()
            } else {
                Style::new().fg(Color::Green).bold()
            };

            Some(
                Row::new(vec![
                    Cell::from(""),
                    Cell::from(""),
                    Cell::from("Monthly Total").style(Style::new().bold()),
                    Cell::from(format!("{:>10.2} {}", monthly_sum, currency)).style(sum_style),
                    Cell::from(""),
                ])
                .style(Style::new().fg(Color::DarkGray)),
            )
        } else {
            None
        };

        let widths = [
            Constraint::Length(12),
            Constraint::Fill(max_payee),
            Constraint::Fill(max_category),
            Constraint::Length(18),
            Constraint::Fill(max_recurrence),
        ];

        let count = self.schedules.len();
        let title = format!(" Schedule ({}) ", count);

        let mut table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(
                Style::new()
                    .add_modifier(Modifier::REVERSED)
                    .fg(Color::Cyan),
            )
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(border_type)
                    .border_style(border_style)
                    .title(title)
                    .title_style(Style::new().bold()),
            );

        if let Some(footer_row) = footer {
            table = table.footer(footer_row);
        }

        frame.render_stateful_widget(table, schedule_area, &mut self.nav.table_state);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: schedule_area.right().saturating_sub(1),
            y: schedule_area.y + 1,
            width: 1,
            height: schedule_area.height.saturating_sub(2),
        };

        frame.render_stateful_widget(scrollbar, scrollbar_area, &mut self.nav.scroll_state);

        if has_suggestions {
            let suggestions_area = layout[1];
            self.render_suggestions(frame, suggestions_area, focused);
        }
    }
}

impl ScheduleView {
    fn render_suggestion_row(s: &RecurringSuggestion, is_ignored: bool) -> Row<'static> {
        let grey_style = Style::new().fg(Color::DarkGray);

        let amount_style = if is_ignored {
            grey_style
        } else if s.mean_amount < Decimal::ZERO {
            Style::new().fg(Color::Red)
        } else {
            Style::new().fg(Color::Green)
        };

        let conf = s.confidence / 10;
        let conf_style = if is_ignored {
            grey_style
        } else if conf >= 80 {
            Style::new().fg(Color::Green)
        } else if conf >= 50 {
            Style::new().fg(Color::Yellow)
        } else {
            Style::new().fg(Color::Red)
        };

        let base_style = if is_ignored { grey_style } else { Style::new() };

        Row::new(vec![
            Cell::from(s.description.clone()).style(base_style),
            Cell::from(s.category.clone()).style(base_style),
            Cell::from(s.variance_display()).style(amount_style),
            Cell::from(s.recurrence_display()).style(base_style),
            Cell::from(truncate(&s.next_date, 10)).style(base_style),
            Cell::from(s.confidence_display()).style(conf_style),
        ])
    }

    fn render_suggestions(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        let viewport_height = area.height.saturating_sub(3) as usize;
        self.suggestions_nav.set_viewport_height(viewport_height);

        let (border_style, border_type) = if focused && self.section == ScheduleSection::Suggestions
        {
            (Style::new().fg(Color::Cyan), BorderType::Double)
        } else {
            (Style::new().fg(Color::DarkGray), BorderType::Plain)
        };

        let header = Row::new(vec![
            Cell::from("Payee"),
            Cell::from("Category"),
            Cell::from("Amount"),
            Cell::from("Recurrence"),
            Cell::from("Next"),
            Cell::from("Conf"),
        ])
        .style(Style::new().bold().fg(Color::Yellow))
        .height(1);

        let (max_payee, max_category, max_recurrence) = max_schedule_column_widths(
            self.suggestions
                .iter()
                .chain(self.ignored_suggestions.iter()),
            |s| {
                (
                    s.description.width() as u16,
                    s.category.width() as u16,
                    s.recurrence_display().width() as u16,
                )
            },
        );

        let mut rows: Vec<Row> = self
            .suggestions
            .iter()
            .map(|s| Self::render_suggestion_row(s, false))
            .collect();

        if !self.ignored_suggestions.is_empty() {
            rows.push(Row::new(vec![
                Cell::from("Ignored").style(Style::new().fg(Color::DarkGray).bold()),
                Cell::from(""),
                Cell::from(""),
                Cell::from(""),
                Cell::from(""),
                Cell::from(""),
            ]));

            for s in &self.ignored_suggestions {
                rows.push(Self::render_suggestion_row(s, true));
            }
        }

        let widths = [
            Constraint::Fill(max_payee),
            Constraint::Fill(max_category),
            Constraint::Length(15),
            Constraint::Fill(max_recurrence),
            Constraint::Length(12),
            Constraint::Length(6),
        ];

        let count = self.suggestions.len();
        let title = format!(" Suggested Recurring ({}) ", count);

        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(
                Style::new()
                    .add_modifier(Modifier::REVERSED)
                    .fg(Color::Cyan),
            )
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(border_type)
                    .border_style(border_style)
                    .title(title)
                    .title_style(Style::new().bold()),
            );

        frame.render_stateful_widget(table, area, &mut self.suggestions_nav.table_state);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: area.right().saturating_sub(1),
            y: area.y + 1,
            width: 1,
            height: area.height.saturating_sub(2),
        };

        frame.render_stateful_widget(
            scrollbar,
            scrollbar_area,
            &mut self.suggestions_nav.scroll_state,
        );
    }
}

#[cfg(test)]
mod tests;
