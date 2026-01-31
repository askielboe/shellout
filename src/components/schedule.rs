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

        let (max_payee, max_category, max_recurrence) = {
            let mut max_p = 5_u16;
            let mut max_c = 8_u16;
            let mut max_r = 10_u16;
            for s in &self.schedules {
                max_p = max_p.max(s.description.width() as u16);
                max_c = max_c.max(s.category.width() as u16);
                max_r = max_r.max(s.recurrence.display().width() as u16);
            }
            (max_p, max_c, max_r)
        };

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

        let (max_payee, max_category, max_recurrence) = {
            let all_suggestions = self
                .suggestions
                .iter()
                .chain(self.ignored_suggestions.iter());
            let mut max_p = 5_u16;
            let mut max_c = 8_u16;
            let mut max_r = 10_u16;
            for s in all_suggestions {
                max_p = max_p.max(s.description.width() as u16);
                max_c = max_c.max(s.category.width() as u16);
                max_r = max_r.max(s.recurrence_display().width() as u16);
            }
            (max_p, max_c, max_r)
        };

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
mod tests {
    use super::*;
    use crate::models::Recurrence;
    use rust_decimal_macros::dec;

    fn create_test_schedule(id: &str, next_date: &str, amount: Decimal) -> ScheduledTransaction {
        ScheduledTransaction {
            id: id.to_string(),
            description: "Test".to_string(),
            category: "Test".to_string(),
            amount,
            currency: "DKK".to_string(),
            recurrence: Recurrence::Once,
            next_date: next_date.to_string(),
            created_at: "2025-01-01".to_string(),
        }
    }

    fn create_schedule_with_recurrence(
        id: &str,
        amount: Decimal,
        recurrence: Recurrence,
    ) -> ScheduledTransaction {
        ScheduledTransaction {
            id: id.to_string(),
            description: "Test".to_string(),
            category: "Test".to_string(),
            amount,
            currency: "DKK".to_string(),
            recurrence,
            next_date: "2025-01-15".to_string(),
            created_at: "2025-01-01".to_string(),
        }
    }

    #[test]
    fn test_monthly_sum_empty() {
        let view = ScheduleView::new(vec![]);
        assert_eq!(view.monthly_sum(), dec!(0));
    }

    #[test]
    fn test_monthly_sum_with_monthly_recurrence() {
        let schedules = vec![
            create_schedule_with_recurrence("1", dec!(-100), Recurrence::Monthly(15)),
            create_schedule_with_recurrence("2", dec!(-200), Recurrence::Monthly(1)),
        ];
        let view = ScheduleView::new(schedules);
        assert_eq!(view.monthly_sum(), dec!(-300));
    }

    #[test]
    fn test_monthly_sum_with_mixed_recurrences() {
        let schedules = vec![
            create_schedule_with_recurrence("1", dec!(-120), Recurrence::Monthly(15)),
            create_schedule_with_recurrence("2", dec!(-1200), Recurrence::Yearly),
        ];
        let view = ScheduleView::new(schedules);
        let sum = view.monthly_sum().round_dp(2);
        assert_eq!(sum, dec!(-220));
    }

    #[test]
    fn test_monthly_sum_with_once_recurrence() {
        let schedules = vec![
            create_schedule_with_recurrence("1", dec!(-100), Recurrence::Once),
            create_schedule_with_recurrence("2", dec!(-200), Recurrence::Monthly(15)),
        ];
        let view = ScheduleView::new(schedules);
        assert_eq!(view.monthly_sum(), dec!(-200));
    }

    #[test]
    fn test_schedule_view_initialization() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-15", dec!(-100)),
            create_test_schedule("2", "2025-02-15", dec!(-200)),
        ];

        let view = ScheduleView::new(schedules);

        assert_eq!(view.schedules.len(), 2);
        assert_eq!(view.nav.selected(), Some(0));
    }

    #[test]
    fn test_schedule_view_empty() {
        let view = ScheduleView::new(vec![]);

        assert_eq!(view.schedules.len(), 0);
        assert_eq!(view.nav.selected(), None);
    }

    #[test]
    fn test_schedule_view_navigation() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-15", dec!(-100)),
            create_test_schedule("2", "2025-02-15", dec!(-200)),
            create_test_schedule("3", "2025-03-15", dec!(-300)),
        ];

        let mut view = ScheduleView::new(schedules);

        assert_eq!(view.nav.selected(), Some(0));

        view.next();
        assert_eq!(view.nav.selected(), Some(1));

        view.next();
        assert_eq!(view.nav.selected(), Some(2));

        view.next();
        assert_eq!(view.nav.selected(), Some(2));

        view.previous();
        assert_eq!(view.nav.selected(), Some(1));

        view.previous();
        assert_eq!(view.nav.selected(), Some(0));

        view.previous();
        assert_eq!(view.nav.selected(), Some(0));
    }

    #[test]
    fn test_toggle_section() {
        let schedules = vec![create_test_schedule("1", "2025-01-15", dec!(-100))];
        let mut view = ScheduleView::new(schedules);
        view.set_suggestions(vec![create_test_suggestion("s1", "Netflix")], vec![]);

        assert_eq!(view.section, ScheduleSection::Schedules);

        view.toggle_section();
        assert_eq!(view.section, ScheduleSection::Suggestions);
        assert_eq!(view.suggestions_nav.selected(), Some(0));

        view.toggle_section();
        assert_eq!(view.section, ScheduleSection::Schedules);
    }

    #[test]
    fn test_toggle_section_no_suggestions() {
        let schedules = vec![create_test_schedule("1", "2025-01-15", dec!(-100))];
        let mut view = ScheduleView::new(schedules);

        assert_eq!(view.section, ScheduleSection::Schedules);
        view.toggle_section();
        assert_eq!(view.section, ScheduleSection::Schedules);
    }

    #[test]
    fn test_toggle_section_no_schedules() {
        let mut view = ScheduleView::new(vec![]);
        view.set_suggestions(vec![create_test_suggestion("s1", "Netflix")], vec![]);
        view.section = ScheduleSection::Suggestions;
        view.suggestions_nav.select(Some(0));

        view.toggle_section();
        assert_eq!(view.section, ScheduleSection::Suggestions);
    }

    #[test]
    fn test_schedule_view_delete() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-15", dec!(-100)),
            create_test_schedule("2", "2025-02-15", dec!(-200)),
            create_test_schedule("3", "2025-03-15", dec!(-300)),
        ];

        let mut view = ScheduleView::new(schedules);
        view.next();
        assert_eq!(view.nav.selected(), Some(1));

        let deleted_id = view.delete_selected();
        assert_eq!(deleted_id, Some("2".to_string()));
        assert_eq!(view.schedules.len(), 2);
        assert_eq!(view.nav.selected(), Some(1));
        assert_eq!(view.schedules[1].id, "3");
    }

    #[test]
    fn test_schedule_view_delete_last() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-15", dec!(-100)),
            create_test_schedule("2", "2025-02-15", dec!(-200)),
        ];

        let mut view = ScheduleView::new(schedules);
        view.next();
        assert_eq!(view.nav.selected(), Some(1));

        let deleted_id = view.delete_selected();
        assert_eq!(deleted_id, Some("2".to_string()));
        assert_eq!(view.schedules.len(), 1);
        assert_eq!(view.nav.selected(), Some(0));
    }

    #[test]
    fn test_schedule_view_add_maintains_order() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-15", dec!(-100)),
            create_test_schedule("3", "2025-03-15", dec!(-300)),
        ];

        let mut view = ScheduleView::new(schedules);
        view.add(create_test_schedule("2", "2025-02-15", dec!(-200)));

        assert_eq!(view.schedules.len(), 3);
        assert_eq!(view.schedules[0].id, "1");
        assert_eq!(view.schedules[1].id, "2");
        assert_eq!(view.schedules[2].id, "3");
        assert_eq!(view.nav.selected(), Some(1));
    }

    fn create_test_suggestion(id: &str, description: &str) -> RecurringSuggestion {
        RecurringSuggestion {
            id: id.to_string(),
            description: description.to_string(),
            category: "Test".to_string(),
            mean_amount: dec!(-100),
            amount_variance_pct: 0.0,
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            confidence: 850,
        }
    }

    #[test]
    fn test_set_suggestions_with_ignored() {
        let mut view = ScheduleView::new(vec![]);
        let suggestions = vec![create_test_suggestion("1", "Netflix")];
        let ignored = vec![create_test_suggestion("2", "Spotify")];

        view.set_suggestions(suggestions, ignored);

        assert_eq!(view.suggestions.len(), 1);
        assert_eq!(view.ignored_suggestions.len(), 1);
        assert_eq!(view.total_suggestion_rows(), 3);
    }

    #[test]
    fn test_total_suggestion_rows_empty() {
        let view = ScheduleView::new(vec![]);
        assert_eq!(view.total_suggestion_rows(), 0);
    }

    #[test]
    fn test_total_suggestion_rows_only_active() {
        let mut view = ScheduleView::new(vec![]);
        view.set_suggestions(
            vec![
                create_test_suggestion("1", "A"),
                create_test_suggestion("2", "B"),
            ],
            vec![],
        );
        assert_eq!(view.total_suggestion_rows(), 2);
    }

    #[test]
    fn test_total_suggestion_rows_with_ignored() {
        let mut view = ScheduleView::new(vec![]);
        view.set_suggestions(
            vec![create_test_suggestion("1", "A")],
            vec![create_test_suggestion("2", "B")],
        );
        assert_eq!(view.total_suggestion_rows(), 3);
    }

    #[test]
    fn test_suggestion_at_index_active() {
        let mut view = ScheduleView::new(vec![]);
        view.set_suggestions(
            vec![create_test_suggestion("1", "Netflix")],
            vec![create_test_suggestion("2", "Spotify")],
        );

        let (suggestion, is_ignored) = view.suggestion_at_index(0).unwrap();
        assert_eq!(suggestion.description, "Netflix");
        assert!(!is_ignored);
    }

    #[test]
    fn test_suggestion_at_index_ignored() {
        let mut view = ScheduleView::new(vec![]);
        view.set_suggestions(
            vec![create_test_suggestion("1", "Netflix")],
            vec![create_test_suggestion("2", "Spotify")],
        );

        let (suggestion, is_ignored) = view.suggestion_at_index(2).unwrap();
        assert_eq!(suggestion.description, "Spotify");
        assert!(is_ignored);
    }

    #[test]
    fn test_suggestion_at_index_header_returns_none() {
        let mut view = ScheduleView::new(vec![]);
        view.set_suggestions(
            vec![create_test_suggestion("1", "Netflix")],
            vec![create_test_suggestion("2", "Spotify")],
        );

        assert!(view.suggestion_at_index(1).is_none());
    }

    #[test]
    fn test_ignore_selected_suggestion_moves_to_ignored() {
        let mut view = ScheduleView::new(vec![]);
        view.set_suggestions(
            vec![
                create_test_suggestion("1", "Netflix"),
                create_test_suggestion("2", "Spotify"),
            ],
            vec![],
        );
        view.section = ScheduleSection::Suggestions;
        view.suggestions_nav.select(Some(0));

        let id = view.ignore_selected_suggestion();

        assert_eq!(id, Some("1".to_string()));
        assert_eq!(view.suggestions.len(), 1);
        assert_eq!(view.ignored_suggestions.len(), 1);
        assert_eq!(view.ignored_suggestions[0].description, "Netflix");
    }

    #[test]
    fn test_selected_suggestion_returns_active() {
        let mut view = ScheduleView::new(vec![]);
        view.set_suggestions(
            vec![create_test_suggestion("1", "Netflix")],
            vec![create_test_suggestion("2", "Spotify")],
        );
        view.section = ScheduleSection::Suggestions;
        view.suggestions_nav.select(Some(0));

        let suggestion = view.selected_suggestion().unwrap();
        assert_eq!(suggestion.description, "Netflix");
    }

    #[test]
    fn test_selected_suggestion_returns_ignored() {
        let mut view = ScheduleView::new(vec![]);
        view.set_suggestions(
            vec![create_test_suggestion("1", "Netflix")],
            vec![create_test_suggestion("2", "Spotify")],
        );
        view.section = ScheduleSection::Suggestions;
        view.suggestions_nav.select(Some(2));

        let suggestion = view.selected_suggestion().unwrap();
        assert_eq!(suggestion.description, "Spotify");
    }

    fn create_schedule_with_details(
        id: &str,
        next_date: &str,
        description: &str,
        category: &str,
        amount: Decimal,
        recurrence: Recurrence,
    ) -> ScheduledTransaction {
        ScheduledTransaction {
            id: id.to_string(),
            description: description.to_string(),
            category: category.to_string(),
            amount,
            currency: "DKK".to_string(),
            recurrence,
            next_date: next_date.to_string(),
            created_at: "2025-01-01".to_string(),
        }
    }

    #[test]
    fn test_update_filter_preserves_selection_when_clearing() {
        let schedules = vec![
            create_schedule_with_details(
                "1",
                "2025-02-01",
                "Rent",
                "Housing",
                dec!(1000),
                Recurrence::Monthly(1),
            ),
            create_schedule_with_details(
                "2",
                "2025-02-01",
                "Netflix",
                "Entertainment",
                dec!(100),
                Recurrence::Monthly(1),
            ),
            create_schedule_with_details(
                "3",
                "2025-02-01",
                "Spotify",
                "Entertainment",
                dec!(50),
                Recurrence::Monthly(1),
            ),
        ];
        let mut view = ScheduleView::new(schedules);

        // Select Netflix (index 1)
        view.nav.select(Some(1));
        let selected_before = view.nav.selected();

        // Apply a filter that includes Netflix
        view.filter.activate();
        view.filter.input.text = "Netflix".to_string();
        view.update_filter();

        // Clear the filter
        view.filter.deactivate();
        view.update_filter();

        // Selection should be preserved
        assert_eq!(view.nav.selected(), selected_before);
    }

    #[test]
    fn test_cycle_sort_same_column_toggles_direction() {
        let mut view = ScheduleView::new(vec![]);
        assert_eq!(view.sort_column, ScheduleSortColumn::NextDate);
        assert!(view.sort_ascending);

        view.cycle_sort(ScheduleSortColumn::NextDate);
        assert_eq!(view.sort_column, ScheduleSortColumn::NextDate);
        assert!(!view.sort_ascending);

        view.cycle_sort(ScheduleSortColumn::NextDate);
        assert!(view.sort_ascending);
    }

    #[test]
    fn test_cycle_sort_different_column_changes_column() {
        let mut view = ScheduleView::new(vec![]);
        assert_eq!(view.sort_column, ScheduleSortColumn::NextDate);

        view.cycle_sort(ScheduleSortColumn::Amount);
        assert_eq!(view.sort_column, ScheduleSortColumn::Amount);
        assert!(!view.sort_ascending);
    }

    #[test]
    fn test_cycle_sort_text_columns_default_ascending() {
        let mut view = ScheduleView::new(vec![]);

        view.cycle_sort(ScheduleSortColumn::Payee);
        assert!(view.sort_ascending);

        view.cycle_sort(ScheduleSortColumn::Category);
        assert!(view.sort_ascending);

        view.cycle_sort(ScheduleSortColumn::NextDate);
        assert!(view.sort_ascending);
    }

    #[test]
    fn test_cycle_sort_numeric_columns_default_descending() {
        let mut view = ScheduleView::new(vec![]);

        view.cycle_sort(ScheduleSortColumn::Amount);
        assert!(!view.sort_ascending);

        view.cycle_sort(ScheduleSortColumn::Recurrence);
        assert!(!view.sort_ascending);
    }

    #[test]
    fn test_sort_column_next_cycles_through_all() {
        let col = ScheduleSortColumn::NextDate;
        let col = col.next();
        assert_eq!(col, ScheduleSortColumn::Payee);
        let col = col.next();
        assert_eq!(col, ScheduleSortColumn::Category);
        let col = col.next();
        assert_eq!(col, ScheduleSortColumn::Amount);
        let col = col.next();
        assert_eq!(col, ScheduleSortColumn::Recurrence);
        let col = col.next();
        assert_eq!(col, ScheduleSortColumn::NextDate);
    }

    #[test]
    fn test_apply_sort_by_next_date() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-15", dec!(-100)),
            create_test_schedule("2", "2025-01-05", dec!(-200)),
            create_test_schedule("3", "2025-01-10", dec!(-150)),
        ];

        let mut view = ScheduleView::new(schedules);
        view.sort_column = ScheduleSortColumn::NextDate;
        view.sort_ascending = true;
        view.apply_sort();

        assert_eq!(view.schedules[0].next_date, "2025-01-05");
        assert_eq!(view.schedules[1].next_date, "2025-01-10");
        assert_eq!(view.schedules[2].next_date, "2025-01-15");
    }

    #[test]
    fn test_apply_sort_by_amount() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-15", dec!(-100)),
            create_test_schedule("2", "2025-01-15", dec!(-300)),
            create_test_schedule("3", "2025-01-15", dec!(-200)),
        ];

        let mut view = ScheduleView::new(schedules);
        view.sort_column = ScheduleSortColumn::Amount;
        view.sort_ascending = true;
        view.apply_sort();

        assert_eq!(view.schedules[0].amount, dec!(-300));
        assert_eq!(view.schedules[1].amount, dec!(-200));
        assert_eq!(view.schedules[2].amount, dec!(-100));
    }

    #[test]
    fn test_apply_sort_by_payee_case_insensitive() {
        let schedules = vec![
            create_schedule_with_details(
                "1",
                "2025-01-15",
                "Zebra",
                "Test",
                dec!(-100),
                Recurrence::Once,
            ),
            create_schedule_with_details(
                "2",
                "2025-01-15",
                "apple",
                "Test",
                dec!(-100),
                Recurrence::Once,
            ),
            create_schedule_with_details(
                "3",
                "2025-01-15",
                "Banana",
                "Test",
                dec!(-100),
                Recurrence::Once,
            ),
        ];

        let mut view = ScheduleView::new(schedules);
        view.sort_column = ScheduleSortColumn::Payee;
        view.sort_ascending = true;
        view.apply_sort();

        assert_eq!(view.schedules[0].description, "apple");
        assert_eq!(view.schedules[1].description, "Banana");
        assert_eq!(view.schedules[2].description, "Zebra");
    }

    #[test]
    fn test_apply_sort_descending() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-05", dec!(-100)),
            create_test_schedule("2", "2025-01-15", dec!(-200)),
            create_test_schedule("3", "2025-01-10", dec!(-150)),
        ];

        let mut view = ScheduleView::new(schedules);
        view.sort_column = ScheduleSortColumn::NextDate;
        view.sort_ascending = false;
        view.apply_sort();

        assert_eq!(view.schedules[0].next_date, "2025-01-15");
        assert_eq!(view.schedules[1].next_date, "2025-01-10");
        assert_eq!(view.schedules[2].next_date, "2025-01-05");
    }

    #[test]
    fn test_refresh_preserves_sort() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-15", dec!(-100)),
            create_test_schedule("2", "2025-01-05", dec!(-200)),
        ];

        let mut view = ScheduleView::new(schedules);
        view.sort_column = ScheduleSortColumn::NextDate;
        view.sort_ascending = true;
        view.apply_sort();

        let new_schedules = vec![
            create_test_schedule("3", "2025-01-20", dec!(-300)),
            create_test_schedule("4", "2025-01-01", dec!(-400)),
        ];

        view.refresh(new_schedules);

        assert_eq!(view.schedules[0].next_date, "2025-01-01");
        assert_eq!(view.schedules[1].next_date, "2025-01-20");
    }

    #[test]
    fn test_add_applies_sort() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-05", dec!(-100)),
            create_test_schedule("2", "2025-01-15", dec!(-200)),
        ];

        let mut view = ScheduleView::new(schedules);
        view.sort_column = ScheduleSortColumn::NextDate;
        view.sort_ascending = true;
        view.apply_sort();

        view.add(create_test_schedule("3", "2025-01-10", dec!(-150)));

        assert_eq!(view.schedules[0].next_date, "2025-01-05");
        assert_eq!(view.schedules[1].next_date, "2025-01-10");
        assert_eq!(view.schedules[2].next_date, "2025-01-15");
        assert_eq!(view.nav.selected(), Some(1));
    }
}
