use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::Line,
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph},
    Frame,
};
use rust_decimal::Decimal;

use crate::action::Action;
use crate::models::{Recurrence, ScheduledTransaction};
use crate::picker::CategoryPicker;
use crate::recurring::RecurringSuggestion;
use crate::state::AppState;
use crate::utils::display_width_up_to;

use super::{Modal, ModalResult};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ScheduleField {
    Description,
    Category,
    Amount,
    Recurrence,
    NextDate,
}

pub struct ScheduleEditorModal {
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

impl ScheduleEditorModal {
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

    pub fn from_suggestion(suggestion: &RecurringSuggestion, categories: Vec<String>) -> Self {
        let recurrence_options = Recurrence::all_options();
        let recurrence_index = recurrence_options.iter()
            .position(|r| r == &suggestion.recurrence)
            .unwrap_or(0);

        let mut category_picker = CategoryPicker::new(categories);
        category_picker.input.text = suggestion.category.clone();
        category_picker.update_filter();

        Self {
            id: None,
            description: suggestion.description.clone(),
            category: suggestion.category.clone(),
            amount: format!("{:.2}", suggestion.mean_amount),
            currency: "DKK".to_string(),
            recurrence: suggestion.recurrence,
            next_date: suggestion.next_date.clone(),
            field_focus: ScheduleField::Description,
            recurrence_picker_open: false,
            recurrence_index,
            category_picker,
            cursor_pos: 0,
        }
    }

    fn current_field_value(&self) -> &str {
        match self.field_focus {
            ScheduleField::Description => &self.description,
            ScheduleField::Category => &self.category_picker.input.text,
            ScheduleField::Amount => &self.amount,
            ScheduleField::NextDate => &self.next_date,
            ScheduleField::Recurrence => "",
        }
    }

    fn next_field(&mut self) {
        self.cursor_pos = match self.field_focus {
            ScheduleField::Description => self.category_picker.input.text.chars().count(),
            ScheduleField::Category => self.amount.chars().count(),
            ScheduleField::Amount => self.next_date.chars().count(),
            ScheduleField::NextDate => 0,
            ScheduleField::Recurrence => self.description.chars().count(),
        };
        self.field_focus = match self.field_focus {
            ScheduleField::Description => ScheduleField::Category,
            ScheduleField::Category => ScheduleField::Amount,
            ScheduleField::Amount => ScheduleField::NextDate,
            ScheduleField::NextDate => ScheduleField::Recurrence,
            ScheduleField::Recurrence => ScheduleField::Description,
        };
    }

    fn prev_field(&mut self) {
        self.cursor_pos = match self.field_focus {
            ScheduleField::Description => 0,
            ScheduleField::Category => self.description.chars().count(),
            ScheduleField::Amount => self.category_picker.input.text.chars().count(),
            ScheduleField::NextDate => self.amount.chars().count(),
            ScheduleField::Recurrence => self.next_date.chars().count(),
        };
        self.field_focus = match self.field_focus {
            ScheduleField::Description => ScheduleField::Recurrence,
            ScheduleField::Category => ScheduleField::Description,
            ScheduleField::Amount => ScheduleField::Category,
            ScheduleField::NextDate => ScheduleField::Amount,
            ScheduleField::Recurrence => ScheduleField::NextDate,
        };
    }

    fn cursor_display_offset(&self) -> usize {
        display_width_up_to(self.current_field_value(), self.cursor_pos)
    }

    pub fn to_scheduled_transaction(&self) -> Option<ScheduledTransaction> {
        use chrono::Datelike;
        let amount: Decimal = self.amount.parse().ok()?;
        let parsed_date = chrono::NaiveDate::parse_from_str(&self.next_date, "%Y-%m-%d").ok()?;
        let next_date = parsed_date.format("%Y-%m-%d").to_string();
        let id = self.id.clone().unwrap_or_else(|| {
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            self.description.hash(&mut hasher);
            next_date.hash(&mut hasher);
            amount.to_string().hash(&mut hasher);
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0).hash(&mut hasher);
            format!("sched_{:016x}", hasher.finish())
        });

        let recurrence = match self.recurrence {
            Recurrence::Monthly(_) => Recurrence::Monthly(parsed_date.day() as u8),
            other => other,
        };

        Some(ScheduledTransaction {
            id,
            description: self.description.clone(),
            category: self.category.clone(),
            amount,
            currency: self.currency.clone(),
            recurrence,
            next_date,
            created_at: chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        })
    }

    fn handle_recurrence_picker_key(&mut self, key: KeyEvent) -> ModalResult {
        match key.code {
            KeyCode::Esc => {
                self.recurrence_picker_open = false;
                ModalResult::Continue
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let options = Recurrence::all_options();
                self.recurrence_index = (self.recurrence_index + 1).min(options.len() - 1);
                ModalResult::Continue
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.recurrence_index = self.recurrence_index.saturating_sub(1);
                ModalResult::Continue
            }
            KeyCode::Enter => {
                let options = Recurrence::all_options();
                if let Some(recurrence) = options.get(self.recurrence_index) {
                    self.recurrence = *recurrence;
                }
                self.recurrence_picker_open = false;
                ModalResult::Continue
            }
            _ => ModalResult::Continue,
        }
    }

    fn handle_field_key(&mut self, key: KeyEvent) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Tab => {
                self.next_field();
                ModalResult::Continue
            }
            KeyCode::BackTab => {
                self.prev_field();
                ModalResult::Continue
            }
            KeyCode::Enter => self.handle_enter(),
            KeyCode::Down if self.field_focus == ScheduleField::Category => {
                self.category_picker.next();
                self.category = self.category_picker.input_or_selected().to_string();
                ModalResult::Continue
            }
            KeyCode::Up if self.field_focus == ScheduleField::Category => {
                self.category_picker.previous();
                self.category = self.category_picker.input_or_selected().to_string();
                ModalResult::Continue
            }
            KeyCode::Left => {
                if self.cursor_pos > 0 {
                    self.cursor_pos -= 1;
                }
                ModalResult::Continue
            }
            KeyCode::Right => {
                let len = self.current_field_value().chars().count();
                if self.cursor_pos < len {
                    self.cursor_pos += 1;
                }
                ModalResult::Continue
            }
            KeyCode::Backspace => self.handle_backspace(),
            KeyCode::Char(c) => self.handle_char(c),
            _ => ModalResult::Continue,
        }
    }

    fn handle_enter(&mut self) -> ModalResult {
        match self.field_focus {
            ScheduleField::Recurrence => {
                self.recurrence_picker_open = true;
                ModalResult::Continue
            }
            ScheduleField::Category => {
                let selected = self.category_picker.input_or_selected().to_string();
                self.category_picker.input.text = selected.clone();
                self.category_picker.update_filter();
                self.category = selected;
                self.next_field();
                ModalResult::Continue
            }
            _ => ModalResult::Action(Action::SaveSchedule),
        }
    }

    fn handle_backspace(&mut self) -> ModalResult {
        if self.cursor_pos == 0 {
            return ModalResult::Continue;
        }
        let pos = self.cursor_pos - 1;
        match self.field_focus {
            ScheduleField::Description => { self.description.remove(pos); }
            ScheduleField::Category => {
                self.category_picker.input.text.remove(pos);
                self.category_picker.update_filter();
                self.category = self.category_picker.input_or_selected().to_string();
            }
            ScheduleField::Amount => { self.amount.remove(pos); }
            ScheduleField::NextDate => { self.next_date.remove(pos); }
            ScheduleField::Recurrence => {}
        }
        self.cursor_pos -= 1;
        ModalResult::Continue
    }

    fn handle_char(&mut self, c: char) -> ModalResult {
        let pos = self.cursor_pos;
        match self.field_focus {
            ScheduleField::Description => {
                self.description.insert(pos, c);
                self.cursor_pos += 1;
            }
            ScheduleField::Category => {
                self.category_picker.input.text.insert(pos, c);
                self.category_picker.update_filter();
                self.category = self.category_picker.input_or_selected().to_string();
                self.cursor_pos += 1;
            }
            ScheduleField::Amount if c.is_ascii_digit() || c == '.' || c == '-' => {
                self.amount.insert(pos, c);
                self.cursor_pos += 1;
            }
            ScheduleField::NextDate if c.is_ascii_digit() || c == '-' => {
                self.next_date.insert(pos, c);
                self.cursor_pos += 1;
            }
            _ => {}
        }
        ModalResult::Continue
    }

    fn render_fields(&self, frame: &mut Frame, field_layout: &[Rect]) {
        let fields = [
            ("Description", &self.description, ScheduleField::Description),
            ("Category", &self.category, ScheduleField::Category),
            ("Amount", &self.amount, ScheduleField::Amount),
            ("Next Date", &self.next_date, ScheduleField::NextDate),
        ];

        for (i, (label, value, field)) in fields.iter().enumerate() {
            let is_focused = self.field_focus == *field;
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
                self.category_picker.input.text.as_str()
            } else {
                value.as_str()
            };

            let text = Paragraph::new(display_value).block(field_block);
            frame.render_widget(text, field_layout[i]);

            if is_focused && !self.recurrence_picker_open {
                let cursor_x = field_layout[i].x + 1 + self.cursor_display_offset() as u16;
                let cursor_y = field_layout[i].y + 1;
                frame.set_cursor_position((cursor_x, cursor_y));
            }
        }
    }

    fn render_category_suggestions(&self, frame: &mut Frame, inner: Rect, field_layout: &[Rect]) {
        if self.field_focus != ScheduleField::Category || self.category_picker.filtered.is_empty() {
            return;
        }

        let max_suggestions = 6;
        let num_suggestions = self.category_picker.filtered.len().min(max_suggestions);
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

        let items: Vec<ListItem> = self.category_picker.filtered
            .iter()
            .take(max_suggestions)
            .map(|cat| ListItem::new(Line::from(cat.as_str())))
            .collect();

        let list = List::new(items)
            .block(suggestions_block)
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED).fg(Color::Cyan))
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, suggestions_area, &mut self.category_picker.list_state.clone());
    }

    fn render_recurrence_field(&self, frame: &mut Frame, area: Rect) {
        let border_style = if self.field_focus == ScheduleField::Recurrence {
            Style::new().fg(Color::Yellow)
        } else {
            Style::new().fg(Color::DarkGray)
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(" Recurrence (Enter to change) ");
        let text = Paragraph::new(self.recurrence.display()).block(block);
        frame.render_widget(text, area);
    }

    fn render_recurrence_picker(&self, frame: &mut Frame, popup_area: Rect, popup_width: u16, popup_height: u16) {
        if !self.recurrence_picker_open {
            return;
        }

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
            .skip(self.recurrence_index.saturating_sub(picker_height as usize / 2))
            .take(picker_height as usize - 2)
            .map(|(i, r)| {
                let style = if i == self.recurrence_index {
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

impl Modal for ScheduleEditorModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        if self.recurrence_picker_open {
            self.handle_recurrence_picker_key(key)
        } else {
            self.handle_field_key(key)
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let popup_width = 60.min(area.width.saturating_sub(4));
        let popup_height = 24.min(area.height.saturating_sub(4));

        let popup_area = Rect {
            x: (area.width - popup_width) / 2,
            y: (area.height - popup_height) / 2,
            width: popup_width,
            height: popup_height,
        };

        frame.render_widget(Clear, popup_area);

        let title = if self.id.is_some() { " Edit Schedule " } else { " New Schedule " };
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

        self.render_fields(frame, &field_layout);
        self.render_category_suggestions(frame, inner, &field_layout);
        self.render_recurrence_field(frame, field_layout[4]);
        self.render_recurrence_picker(frame, popup_area, popup_width, popup_height);
    }

    fn help_text(&self) -> &'static str {
        " Tab: next field | Enter: save | Esc: cancel"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{key, test_state};

    #[test]
    fn test_new_creates_empty_form() {
        let modal = ScheduleEditorModal::new(vec!["Food".into()]);
        assert!(modal.id.is_none());
        assert!(modal.description.is_empty());
        assert!(modal.amount.is_empty());
        assert_eq!(modal.recurrence, Recurrence::Once);
        assert_eq!(modal.field_focus, ScheduleField::Description);
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_tab_moves_to_next_field() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        assert_eq!(modal.field_focus, ScheduleField::Description);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::Category);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::Amount);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::NextDate);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::Recurrence);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::Description);
    }

    #[test]
    fn test_backtab_moves_to_prev_field() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.handle_key(key(KeyCode::BackTab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::Recurrence);
    }

    #[test]
    fn test_typing_in_description() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.handle_key(key(KeyCode::Char('R')), &test_state());
        modal.handle_key(key(KeyCode::Char('e')), &test_state());
        modal.handle_key(key(KeyCode::Char('n')), &test_state());
        modal.handle_key(key(KeyCode::Char('t')), &test_state());

        assert_eq!(modal.description, "Rent");
    }

    #[test]
    fn test_typing_in_amount() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.field_focus = ScheduleField::Amount;
        modal.cursor_pos = 0;

        modal.handle_key(key(KeyCode::Char('1')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        modal.handle_key(key(KeyCode::Char('.')), &test_state());
        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());

        assert_eq!(modal.amount, "100.50");
    }

    #[test]
    fn test_amount_rejects_letters() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.field_focus = ScheduleField::Amount;
        modal.cursor_pos = 0;

        modal.handle_key(key(KeyCode::Char('a')), &test_state());
        modal.handle_key(key(KeyCode::Char('b')), &test_state());

        assert!(modal.amount.is_empty());
    }

    #[test]
    fn test_backspace_removes_char() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = "Test".into();
        modal.cursor_pos = 4;

        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.description, "Tes");
    }

    #[test]
    fn test_enter_on_recurrence_opens_picker() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.field_focus = ScheduleField::Recurrence;

        modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(modal.recurrence_picker_open);
    }

    #[test]
    fn test_recurrence_picker_navigation() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.recurrence_picker_open = true;
        modal.recurrence_index = 0;

        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.recurrence_index, 1);

        modal.handle_key(key(KeyCode::Up), &test_state());
        assert_eq!(modal.recurrence_index, 0);
    }

    #[test]
    fn test_recurrence_picker_select() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.recurrence_picker_open = true;
        modal.recurrence_index = 1;

        modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(!modal.recurrence_picker_open);
        assert_eq!(modal.recurrence, Recurrence::all_options()[1]);
    }

    #[test]
    fn test_recurrence_picker_escape() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.recurrence_picker_open = true;

        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(!modal.recurrence_picker_open);
        assert!(matches!(result, ModalResult::Continue));
    }

    #[test]
    fn test_enter_saves_schedule() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = "Rent".into();
        modal.amount = "1000".into();

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Action(Action::SaveSchedule)));
    }

    #[test]
    fn test_to_scheduled_transaction_valid() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = "Rent".into();
        modal.category = "Housing".into();
        modal.amount = "1000.00".into();
        modal.next_date = "2025-01-15".into();
        modal.recurrence = Recurrence::Monthly(15);

        let schedule = modal.to_scheduled_transaction();
        assert!(schedule.is_some());

        let s = schedule.unwrap();
        assert_eq!(s.description, "Rent");
        assert_eq!(s.category, "Housing");
        assert_eq!(s.amount.to_string(), "1000.00");
        assert!(matches!(s.recurrence, Recurrence::Monthly(_)));
    }

    #[test]
    fn test_to_scheduled_transaction_monthly_uses_next_date_day() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = "Rent".into();
        modal.amount = "1000.00".into();
        modal.next_date = "2025-01-20".into();
        modal.recurrence = Recurrence::Monthly(1);

        let schedule = modal.to_scheduled_transaction().unwrap();
        assert!(matches!(schedule.recurrence, Recurrence::Monthly(20)));
    }

    #[test]
    fn test_to_scheduled_transaction_invalid_amount() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = "Rent".into();
        modal.amount = "invalid".into();

        assert!(modal.to_scheduled_transaction().is_none());
    }

    #[test]
    fn test_to_scheduled_transaction_invalid_date() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = "Rent".into();
        modal.amount = "1000.00".into();
        modal.next_date = "invalid".into();

        assert!(modal.to_scheduled_transaction().is_none());
    }

    #[test]
    fn test_to_scheduled_transaction_normalizes_date() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = "Rent".into();
        modal.category = "Housing".into();
        modal.amount = "1000.00".into();
        modal.next_date = "2026-6-1".into();

        let schedule = modal.to_scheduled_transaction().unwrap();
        assert_eq!(schedule.next_date, "2026-06-01");
    }

    #[test]
    fn test_cursor_movement() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = "Test".into();
        modal.cursor_pos = 2;

        modal.handle_key(key(KeyCode::Left), &test_state());
        assert_eq!(modal.cursor_pos, 1);

        modal.handle_key(key(KeyCode::Right), &test_state());
        assert_eq!(modal.cursor_pos, 2);
    }

    #[test]
    fn test_cursor_boundaries() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = "Hi".into();
        modal.cursor_pos = 0;

        modal.handle_key(key(KeyCode::Left), &test_state());
        assert_eq!(modal.cursor_pos, 0);

        modal.cursor_pos = 2;
        modal.handle_key(key(KeyCode::Right), &test_state());
        assert_eq!(modal.cursor_pos, 2);
    }

    #[test]
    fn test_enter_on_category_fills_selected() {
        let mut modal = ScheduleEditorModal::new(vec!["Food".into(), "Transport".into()]);
        modal.field_focus = ScheduleField::Category;
        modal.category_picker.input.text = "fo".into();
        modal.category_picker.update_filter();
        modal.category_picker.list_state.select(Some(0));

        modal.handle_key(key(KeyCode::Enter), &test_state());

        assert_eq!(modal.category, "Food");
        assert_eq!(modal.category_picker.input.text, "Food");
        assert_eq!(modal.field_focus, ScheduleField::Amount);
    }

    #[test]
    fn test_enter_on_category_keeps_custom_input() {
        let mut modal = ScheduleEditorModal::new(vec!["Food".into(), "Transport".into()]);
        modal.field_focus = ScheduleField::Category;
        modal.category_picker.input.text = "Custom Category".into();
        modal.category_picker.update_filter();

        modal.handle_key(key(KeyCode::Enter), &test_state());

        assert_eq!(modal.category, "Custom Category");
        assert_eq!(modal.category_picker.input.text, "Custom Category");
        assert_eq!(modal.field_focus, ScheduleField::Amount);
    }
}
