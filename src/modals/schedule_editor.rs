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
use crate::input::TextInput;
use crate::models::{Recurrence, ScheduledTransaction};
use crate::picker::CategoryPicker;
use crate::recurring::RecurringSuggestion;
use crate::state::AppState;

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
    pub description: TextInput,
    pub category: String,
    pub amount: TextInput,
    pub currency: String,
    pub recurrence: Recurrence,
    pub next_date: TextInput,
    pub field_focus: ScheduleField,
    pub recurrence_picker_open: bool,
    pub recurrence_index: usize,
    pub category_picker: CategoryPicker,
}

impl ScheduleEditorModal {
    pub fn new(categories: Vec<String>) -> Self {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        Self {
            id: None,
            description: TextInput::new(),
            category: String::new(),
            amount: TextInput::new(),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Once,
            next_date: TextInput::with_text(today),
            field_focus: ScheduleField::Description,
            recurrence_picker_open: false,
            recurrence_index: 0,
            category_picker: CategoryPicker::new(categories),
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
            description: TextInput::with_text(schedule.description.clone()),
            category: schedule.category.clone(),
            amount: TextInput::with_text(format!("{:.2}", schedule.amount)),
            currency: schedule.currency.clone(),
            recurrence: schedule.recurrence,
            next_date: TextInput::with_text(schedule.next_date.clone()),
            field_focus: ScheduleField::Description,
            recurrence_picker_open: false,
            recurrence_index,
            category_picker,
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
            description: TextInput::with_text(suggestion.description.clone()),
            category: suggestion.category.clone(),
            amount: TextInput::with_text(format!("{:.2}", suggestion.mean_amount)),
            currency: "DKK".to_string(),
            recurrence: suggestion.recurrence,
            next_date: TextInput::with_text(suggestion.next_date.clone()),
            field_focus: ScheduleField::Description,
            recurrence_picker_open: false,
            recurrence_index,
            category_picker,
        }
    }

    fn current_input(&self) -> Option<&TextInput> {
        match self.field_focus {
            ScheduleField::Description => Some(&self.description),
            ScheduleField::Category => Some(&self.category_picker.input),
            ScheduleField::Amount => Some(&self.amount),
            ScheduleField::NextDate => Some(&self.next_date),
            ScheduleField::Recurrence => None,
        }
    }

    fn current_input_mut(&mut self) -> Option<&mut TextInput> {
        match self.field_focus {
            ScheduleField::Description => Some(&mut self.description),
            ScheduleField::Category => Some(&mut self.category_picker.input),
            ScheduleField::Amount => Some(&mut self.amount),
            ScheduleField::NextDate => Some(&mut self.next_date),
            ScheduleField::Recurrence => None,
        }
    }

    fn next_field(&mut self) {
        self.field_focus = match self.field_focus {
            ScheduleField::Description => ScheduleField::Category,
            ScheduleField::Category => ScheduleField::Amount,
            ScheduleField::Amount => ScheduleField::NextDate,
            ScheduleField::NextDate => ScheduleField::Recurrence,
            ScheduleField::Recurrence => ScheduleField::Description,
        };
        if let Some(input) = self.current_input_mut() {
            input.cursor_pos = input.char_count();
        }
    }

    fn prev_field(&mut self) {
        self.field_focus = match self.field_focus {
            ScheduleField::Description => ScheduleField::Recurrence,
            ScheduleField::Category => ScheduleField::Description,
            ScheduleField::Amount => ScheduleField::Category,
            ScheduleField::NextDate => ScheduleField::Amount,
            ScheduleField::Recurrence => ScheduleField::NextDate,
        };
        if let Some(input) = self.current_input_mut() {
            input.cursor_pos = input.char_count();
        }
    }

    pub fn to_scheduled_transaction(&self) -> Option<ScheduledTransaction> {
        use chrono::Datelike;
        let amount: Decimal = self.amount.text.parse().ok()?;
        let parsed_date = chrono::NaiveDate::parse_from_str(&self.next_date.text, "%Y-%m-%d").ok()?;
        let next_date = parsed_date.format("%Y-%m-%d").to_string();
        let id = self.id.clone().unwrap_or_else(|| {
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            self.description.text.hash(&mut hasher);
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
            description: self.description.text.clone(),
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
            KeyCode::Left | KeyCode::Right | KeyCode::Backspace | KeyCode::Home | KeyCode::End => {
                if let Some(input) = self.current_input_mut() {
                    input.handle_key(key.code);
                }
                if self.field_focus == ScheduleField::Category {
                    self.category_picker.update_filter();
                    self.category = self.category_picker.input_or_selected().to_string();
                }
                ModalResult::Continue
            }
            KeyCode::Char(c) => {
                let allowed = match self.field_focus {
                    ScheduleField::Amount => c.is_ascii_digit() || c == '.' || c == '-',
                    ScheduleField::NextDate => c.is_ascii_digit() || c == '-',
                    ScheduleField::Recurrence => false,
                    _ => true,
                };
                if allowed {
                    if let Some(input) = self.current_input_mut() {
                        input.handle_key(key.code);
                    }
                    if self.field_focus == ScheduleField::Category {
                        self.category_picker.update_filter();
                        self.category = self.category_picker.input_or_selected().to_string();
                    }
                }
                ModalResult::Continue
            }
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

    fn render_fields(&self, frame: &mut Frame, field_layout: &[Rect]) {
        let fields: [(&str, &str, ScheduleField); 4] = [
            ("Payee", &self.description.text, ScheduleField::Description),
            ("Category", &self.category_picker.input.text, ScheduleField::Category),
            ("Amount", &self.amount.text, ScheduleField::Amount),
            ("Next Date", &self.next_date.text, ScheduleField::NextDate),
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

            let text = Paragraph::new(*value).block(field_block);
            frame.render_widget(text, field_layout[i]);

            if is_focused && !self.recurrence_picker_open {
                if let Some(input) = self.current_input() {
                    let cursor_x = field_layout[i].x + 1 + input.cursor_display_offset() as u16;
                    let cursor_y = field_layout[i].y + 1;
                    frame.set_cursor_position((cursor_x, cursor_y));
                }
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
        assert!(modal.description.text.is_empty());
        assert!(modal.amount.text.is_empty());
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

        assert_eq!(modal.description.text, "Rent");
    }

    #[test]
    fn test_typing_in_amount() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.field_focus = ScheduleField::Amount;
        modal.amount.cursor_pos = 0;

        modal.handle_key(key(KeyCode::Char('1')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());
        modal.handle_key(key(KeyCode::Char('.')), &test_state());
        modal.handle_key(key(KeyCode::Char('5')), &test_state());
        modal.handle_key(key(KeyCode::Char('0')), &test_state());

        assert_eq!(modal.amount.text, "100.50");
    }

    #[test]
    fn test_amount_rejects_letters() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.field_focus = ScheduleField::Amount;
        modal.amount.cursor_pos = 0;

        modal.handle_key(key(KeyCode::Char('a')), &test_state());
        modal.handle_key(key(KeyCode::Char('b')), &test_state());

        assert!(modal.amount.text.is_empty());
    }

    #[test]
    fn test_backspace_removes_char() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = TextInput::with_text("Test".into());

        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.description.text, "Tes");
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
        modal.description = TextInput::with_text("Rent".into());
        modal.amount = TextInput::with_text("1000".into());

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Action(Action::SaveSchedule)));
    }

    #[test]
    fn test_to_scheduled_transaction_valid() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = TextInput::with_text("Rent".into());
        modal.category = "Housing".into();
        modal.amount = TextInput::with_text("1000.00".into());
        modal.next_date = TextInput::with_text("2025-01-15".into());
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
        modal.description = TextInput::with_text("Rent".into());
        modal.amount = TextInput::with_text("1000.00".into());
        modal.next_date = TextInput::with_text("2025-01-20".into());
        modal.recurrence = Recurrence::Monthly(1);

        let schedule = modal.to_scheduled_transaction().unwrap();
        assert!(matches!(schedule.recurrence, Recurrence::Monthly(20)));
    }

    #[test]
    fn test_to_scheduled_transaction_invalid_amount() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = TextInput::with_text("Rent".into());
        modal.amount = TextInput::with_text("invalid".into());

        assert!(modal.to_scheduled_transaction().is_none());
    }

    #[test]
    fn test_to_scheduled_transaction_invalid_date() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = TextInput::with_text("Rent".into());
        modal.amount = TextInput::with_text("1000.00".into());
        modal.next_date = TextInput::with_text("invalid".into());

        assert!(modal.to_scheduled_transaction().is_none());
    }

    #[test]
    fn test_to_scheduled_transaction_normalizes_date() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = TextInput::with_text("Rent".into());
        modal.category = "Housing".into();
        modal.amount = TextInput::with_text("1000.00".into());
        modal.next_date = TextInput::with_text("2026-6-1".into());

        let schedule = modal.to_scheduled_transaction().unwrap();
        assert_eq!(schedule.next_date, "2026-06-01");
    }

    #[test]
    fn test_cursor_movement() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = TextInput::with_text("Test".into());
        modal.description.cursor_pos = 2;

        modal.handle_key(key(KeyCode::Left), &test_state());
        assert_eq!(modal.description.cursor_pos, 1);

        modal.handle_key(key(KeyCode::Right), &test_state());
        assert_eq!(modal.description.cursor_pos, 2);
    }

    #[test]
    fn test_cursor_boundaries() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = TextInput::with_text("Hi".into());
        modal.description.cursor_pos = 0;

        modal.handle_key(key(KeyCode::Left), &test_state());
        assert_eq!(modal.description.cursor_pos, 0);

        modal.description.cursor_pos = 2;
        modal.handle_key(key(KeyCode::Right), &test_state());
        assert_eq!(modal.description.cursor_pos, 2);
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

    #[test]
    fn test_unicode_input_in_description() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.handle_key(key(KeyCode::Char('ø')), &test_state());
        modal.handle_key(key(KeyCode::Char('l')), &test_state());
        assert_eq!(modal.description.text, "øl");
        assert_eq!(modal.description.cursor_pos, 2);
    }

    #[test]
    fn test_unicode_backspace_in_description() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = TextInput::with_text("æøå".into());
        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.description.text, "æø");
        assert_eq!(modal.description.cursor_pos, 2);
    }

    #[test]
    fn test_unicode_cursor_insert_middle() {
        let mut modal = ScheduleEditorModal::new(vec![]);
        modal.description = TextInput::with_text("æå".into());
        modal.description.cursor_pos = 1;
        modal.handle_key(key(KeyCode::Char('ø')), &test_state());
        assert_eq!(modal.description.text, "æøå");
        assert_eq!(modal.description.cursor_pos, 2);
    }
}
