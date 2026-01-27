use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{
        Block, Borders, Clear, List, ListItem, ListState, Paragraph, Scrollbar,
        ScrollbarOrientation,
    },
};
use rust_decimal::Decimal;

use crate::action::Action;
use crate::input::TextInput;
use crate::models::{Recurrence, ScheduledTransaction, Transaction};
use crate::picker::{CategoryPicker, PayeePicker, StringPicker};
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
    pub description: String,
    pub payee_picker: PayeePicker,
    pub category: String,
    pub amount: TextInput,
    pub currency: String,
    pub recurrence: Recurrence,
    pub recurrence_picker: StringPicker,
    pub next_date: TextInput,
    pub field_focus: ScheduleField,
    pub category_picker: CategoryPicker,
    pub payee_create_selected: bool,
    pub category_create_selected: bool,
}

fn recurrence_display_names() -> Vec<String> {
    Recurrence::all_options()
        .iter()
        .map(|r| r.display())
        .collect()
}

fn render_picker_suggestions(
    frame: &mut Frame,
    picker: &StringPicker,
    inner: Rect,
    field_rect: Rect,
    allow_create: bool,
    create_selected: bool,
) {
    let input_text = picker.input.text.trim();
    let has_create_option = allow_create
        && !input_text.is_empty()
        && !picker
            .filtered
            .iter()
            .any(|f| f.eq_ignore_ascii_case(input_text));

    if picker.filtered.is_empty() && !has_create_option {
        return;
    }

    let max_visible = 6;
    let item_count = picker.filtered.len() + if has_create_option { 1 } else { 0 };
    let suggestions_height = (item_count.min(max_visible) as u16 + 2)
        .min(inner.height.saturating_sub(field_rect.y - inner.y + 3));
    let suggestions_area = Rect {
        x: field_rect.x,
        y: field_rect.y + 3,
        width: field_rect.width,
        height: suggestions_height,
    };

    frame.render_widget(Clear, suggestions_area);

    let suggestions_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(Color::Cyan));

    let mut items: Vec<ListItem> = picker
        .filtered
        .iter()
        .take(if has_create_option {
            max_visible - 1
        } else {
            max_visible
        })
        .map(|item| ListItem::new(Line::from(item.as_str())))
        .collect();

    if has_create_option {
        let create_text = format!("+ Create: {}", input_text);
        let style = Style::new().fg(Color::Green);
        items.push(ListItem::new(Line::from(Span::styled(create_text, style))));
    }

    let list = List::new(items.clone())
        .block(suggestions_block)
        .highlight_style(
            Style::new()
                .add_modifier(Modifier::REVERSED)
                .fg(Color::Cyan),
        )
        .highlight_symbol("> ");

    let mut list_state = if create_selected && has_create_option {
        let mut state = ListState::default();
        state.select(Some(items.len() - 1));
        state
    } else {
        picker.list_state.clone()
    };
    frame.render_stateful_widget(list, suggestions_area, &mut list_state);

    if picker.filtered.len() > max_visible {
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        let scrollbar_area = Rect {
            x: suggestions_area.right().saturating_sub(1),
            y: suggestions_area.y + 1,
            width: 1,
            height: suggestions_area.height.saturating_sub(2),
        };

        frame.render_stateful_widget(scrollbar, scrollbar_area, &mut picker.scroll_state.clone());
    }
}

fn recurrence_from_display(display: &str) -> Recurrence {
    Recurrence::all_options()
        .into_iter()
        .find(|r| r.display() == display)
        .unwrap_or(Recurrence::Once)
}

fn init_recurrence_picker(recurrence: Recurrence) -> StringPicker {
    let mut picker = StringPicker::new(recurrence_display_names());
    picker.update_filter();
    picker.input.text = recurrence.display();
    let display = recurrence.display();
    if let Some(idx) = picker.filtered.iter().position(|r| r == &display) {
        picker.list_state.select(Some(idx));
    }
    picker
}

impl ScheduleEditorModal {
    pub fn new(categories: Vec<String>, payees: Vec<String>) -> Self {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();

        Self {
            id: None,
            description: String::new(),
            payee_picker: PayeePicker::new(payees),
            category: String::new(),
            amount: TextInput::new(),
            currency: "DKK".to_string(),
            recurrence: Recurrence::Once,
            recurrence_picker: init_recurrence_picker(Recurrence::Once),
            next_date: TextInput::with_text(today),
            field_focus: ScheduleField::Description,
            category_picker: CategoryPicker::new(categories),
            payee_create_selected: false,
            category_create_selected: false,
        }
    }

    pub fn from_schedule(
        schedule: &ScheduledTransaction,
        categories: Vec<String>,
        payees: Vec<String>,
    ) -> Self {
        let mut category_picker = CategoryPicker::new(categories);
        category_picker.input.text = schedule.category.clone();
        category_picker.update_filter();

        let mut payee_picker = PayeePicker::new(payees);
        payee_picker.input.text = schedule.description.clone();
        payee_picker.update_filter();

        Self {
            id: Some(schedule.id.clone()),
            description: schedule.description.clone(),
            payee_picker,
            category: schedule.category.clone(),
            amount: TextInput::with_text(format!("{:.2}", schedule.amount)),
            currency: schedule.currency.clone(),
            recurrence: schedule.recurrence,
            recurrence_picker: init_recurrence_picker(schedule.recurrence),
            next_date: TextInput::with_text(schedule.next_date.clone()),
            field_focus: ScheduleField::Description,
            category_picker,
            payee_create_selected: false,
            category_create_selected: false,
        }
    }

    pub fn from_suggestion(
        suggestion: &RecurringSuggestion,
        categories: Vec<String>,
        payees: Vec<String>,
    ) -> Self {
        let mut category_picker = CategoryPicker::new(categories);
        category_picker.input.text = suggestion.category.clone();
        category_picker.update_filter();

        let mut payee_picker = PayeePicker::new(payees);
        payee_picker.input.text = suggestion.description.clone();
        payee_picker.update_filter();

        Self {
            id: None,
            description: suggestion.description.clone(),
            payee_picker,
            category: suggestion.category.clone(),
            amount: TextInput::with_text(format!("{:.2}", suggestion.mean_amount)),
            currency: "DKK".to_string(),
            recurrence: suggestion.recurrence,
            recurrence_picker: init_recurrence_picker(suggestion.recurrence),
            next_date: TextInput::with_text(suggestion.next_date.clone()),
            field_focus: ScheduleField::Description,
            category_picker,
            payee_create_selected: false,
            category_create_selected: false,
        }
    }

    pub fn from_transaction(
        transaction: &Transaction,
        categories: Vec<String>,
        payees: Vec<String>,
    ) -> Self {
        let category = transaction.display_category().to_string();
        let mut category_picker = CategoryPicker::new(categories);
        category_picker.input.text = category.clone();
        category_picker.update_filter();

        let mut payee_picker = PayeePicker::new(payees);
        payee_picker.input.text = transaction.description.clone();
        payee_picker.update_filter();

        let date = transaction
            .date
            .split('T')
            .next()
            .unwrap_or(&transaction.date);
        let day: u8 = date
            .split('-')
            .nth(2)
            .and_then(|d| d.parse().ok())
            .unwrap_or(1);

        Self {
            id: None,
            description: transaction.description.clone(),
            payee_picker,
            category,
            amount: TextInput::with_text(format!("{:.2}", transaction.amount)),
            currency: transaction.currency.clone(),
            recurrence: Recurrence::Monthly(day),
            recurrence_picker: init_recurrence_picker(Recurrence::Monthly(day)),
            next_date: TextInput::with_text(date.to_string()),
            field_focus: ScheduleField::Description,
            category_picker,
            payee_create_selected: false,
            category_create_selected: false,
        }
    }

    fn current_input(&self) -> Option<&TextInput> {
        match self.field_focus {
            ScheduleField::Description => Some(&self.payee_picker.input),
            ScheduleField::Category => Some(&self.category_picker.input),
            ScheduleField::Amount => Some(&self.amount),
            ScheduleField::Recurrence => Some(&self.recurrence_picker.input),
            ScheduleField::NextDate => Some(&self.next_date),
        }
    }

    fn current_input_mut(&mut self) -> Option<&mut TextInput> {
        match self.field_focus {
            ScheduleField::Description => Some(&mut self.payee_picker.input),
            ScheduleField::Category => Some(&mut self.category_picker.input),
            ScheduleField::Amount => Some(&mut self.amount),
            ScheduleField::Recurrence => Some(&mut self.recurrence_picker.input),
            ScheduleField::NextDate => Some(&mut self.next_date),
        }
    }

    fn next_field(&mut self) {
        self.payee_create_selected = false;
        self.category_create_selected = false;
        self.field_focus = match self.field_focus {
            ScheduleField::Description => ScheduleField::Category,
            ScheduleField::Category => ScheduleField::Amount,
            ScheduleField::Amount => ScheduleField::Recurrence,
            ScheduleField::Recurrence => ScheduleField::NextDate,
            ScheduleField::NextDate => ScheduleField::Description,
        };
        if let Some(input) = self.current_input_mut() {
            input.cursor_pos = input.char_count();
        }
    }

    fn prev_field(&mut self) {
        self.payee_create_selected = false;
        self.category_create_selected = false;
        self.field_focus = match self.field_focus {
            ScheduleField::Description => ScheduleField::NextDate,
            ScheduleField::Category => ScheduleField::Description,
            ScheduleField::Amount => ScheduleField::Category,
            ScheduleField::Recurrence => ScheduleField::Amount,
            ScheduleField::NextDate => ScheduleField::Recurrence,
        };
        if let Some(input) = self.current_input_mut() {
            input.cursor_pos = input.char_count();
        }
    }

    fn has_payee_create_option(&self) -> bool {
        let input_text = self.payee_picker.input.text.trim();
        !input_text.is_empty()
            && !self
                .payee_picker
                .filtered
                .iter()
                .any(|f| f.eq_ignore_ascii_case(input_text))
    }

    fn has_category_create_option(&self) -> bool {
        let input_text = self.category_picker.input.text.trim();
        !input_text.is_empty()
            && !self
                .category_picker
                .filtered
                .iter()
                .any(|f| f.eq_ignore_ascii_case(input_text))
    }

    pub fn to_scheduled_transaction(&self) -> Option<ScheduledTransaction> {
        use chrono::Datelike;
        let amount: Decimal = self.amount.text.parse().ok()?;
        let parsed_date =
            chrono::NaiveDate::parse_from_str(&self.next_date.text, "%Y-%m-%d").ok()?;
        let next_date = parsed_date.format("%Y-%m-%d").to_string();
        let id = self.id.clone().unwrap_or_else(|| {
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            self.description.hash(&mut hasher);
            next_date.hash(&mut hasher);
            amount.to_string().hash(&mut hasher);
            chrono::Utc::now()
                .timestamp_nanos_opt()
                .unwrap_or(0)
                .hash(&mut hasher);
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
            KeyCode::Down if self.field_focus == ScheduleField::Description => {
                if self.payee_create_selected {
                } else if self.payee_picker.filtered.is_empty() {
                    if self.has_payee_create_option() {
                        self.payee_create_selected = true;
                    }
                } else {
                    let current = self.payee_picker.list_state.selected().unwrap_or(0);
                    if current >= self.payee_picker.filtered.len() - 1 {
                        if self.has_payee_create_option() {
                            self.payee_picker.list_state.select(None);
                            self.payee_create_selected = true;
                        }
                    } else {
                        self.payee_picker.next();
                    }
                }
                if self.payee_create_selected {
                    self.description = self.payee_picker.input.text.trim().to_string();
                } else {
                    self.description = self.payee_picker.input_or_selected().to_string();
                }
                ModalResult::Continue
            }
            KeyCode::Up if self.field_focus == ScheduleField::Description => {
                if self.payee_create_selected {
                    self.payee_create_selected = false;
                    if !self.payee_picker.filtered.is_empty() {
                        self.payee_picker
                            .list_state
                            .select(Some(self.payee_picker.filtered.len() - 1));
                    }
                } else {
                    self.payee_picker.previous();
                }
                self.description = self.payee_picker.input_or_selected().to_string();
                ModalResult::Continue
            }
            KeyCode::Down if self.field_focus == ScheduleField::Category => {
                if self.category_create_selected {
                } else if self.category_picker.filtered.is_empty() {
                    if self.has_category_create_option() {
                        self.category_create_selected = true;
                    }
                } else {
                    let current = self.category_picker.list_state.selected().unwrap_or(0);
                    if current >= self.category_picker.filtered.len() - 1 {
                        if self.has_category_create_option() {
                            self.category_picker.list_state.select(None);
                            self.category_create_selected = true;
                        }
                    } else {
                        self.category_picker.next();
                    }
                }
                if self.category_create_selected {
                    self.category = self.category_picker.input.text.trim().to_string();
                } else {
                    self.category = self.category_picker.input_or_selected().to_string();
                }
                ModalResult::Continue
            }
            KeyCode::Up if self.field_focus == ScheduleField::Category => {
                if self.category_create_selected {
                    self.category_create_selected = false;
                    if !self.category_picker.filtered.is_empty() {
                        self.category_picker
                            .list_state
                            .select(Some(self.category_picker.filtered.len() - 1));
                    }
                } else {
                    self.category_picker.previous();
                }
                self.category = self.category_picker.input_or_selected().to_string();
                ModalResult::Continue
            }
            KeyCode::Down if self.field_focus == ScheduleField::Recurrence => {
                self.recurrence_picker.next();
                let selected = self.recurrence_picker.input_or_selected();
                self.recurrence = recurrence_from_display(selected);
                ModalResult::Continue
            }
            KeyCode::Up if self.field_focus == ScheduleField::Recurrence => {
                self.recurrence_picker.previous();
                let selected = self.recurrence_picker.input_or_selected();
                self.recurrence = recurrence_from_display(selected);
                ModalResult::Continue
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Backspace | KeyCode::Home | KeyCode::End => {
                if let Some(input) = self.current_input_mut() {
                    input.handle_key(key.code);
                }
                if self.field_focus == ScheduleField::Description {
                    self.payee_create_selected = false;
                    self.payee_picker.update_filter();
                    self.description = self.payee_picker.input_or_selected().to_string();
                }
                if self.field_focus == ScheduleField::Category {
                    self.category_create_selected = false;
                    self.category_picker.update_filter();
                    self.category = self.category_picker.input_or_selected().to_string();
                }
                if self.field_focus == ScheduleField::Recurrence {
                    self.recurrence_picker.update_filter();
                    let selected = self.recurrence_picker.input_or_selected();
                    self.recurrence = recurrence_from_display(selected);
                }
                ModalResult::Continue
            }
            KeyCode::Char(c) => {
                let allowed = match self.field_focus {
                    ScheduleField::Amount => c.is_ascii_digit() || c == '.' || c == '-',
                    ScheduleField::NextDate => c.is_ascii_digit() || c == '-',
                    _ => true,
                };
                if allowed {
                    if let Some(input) = self.current_input_mut() {
                        input.handle_key(key.code);
                    }
                    if self.field_focus == ScheduleField::Description {
                        self.payee_create_selected = false;
                        self.payee_picker.update_filter();
                        self.description = self.payee_picker.input_or_selected().to_string();
                    }
                    if self.field_focus == ScheduleField::Category {
                        self.category_create_selected = false;
                        self.category_picker.update_filter();
                        self.category = self.category_picker.input_or_selected().to_string();
                    }
                    if self.field_focus == ScheduleField::Recurrence {
                        self.recurrence_picker.update_filter();
                        let selected = self.recurrence_picker.input_or_selected();
                        self.recurrence = recurrence_from_display(selected);
                    }
                }
                ModalResult::Continue
            }
            _ => ModalResult::Continue,
        }
    }

    fn handle_enter(&mut self) -> ModalResult {
        match self.field_focus {
            ScheduleField::Description => {
                let selected = self.payee_picker.input_or_selected().to_string();
                self.payee_picker.input.text = selected.clone();
                self.payee_picker.update_filter();
                self.description = selected;
                self.next_field();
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
            ScheduleField::Amount => {
                self.next_field();
                ModalResult::Continue
            }
            ScheduleField::Recurrence => {
                let selected = self.recurrence_picker.input_or_selected().to_string();
                self.recurrence_picker.input.text = selected.clone();
                self.recurrence_picker.update_filter();
                self.recurrence = recurrence_from_display(&selected);
                self.next_field();
                ModalResult::Continue
            }
            ScheduleField::NextDate => ModalResult::Action(Action::SaveSchedule),
        }
    }

    fn render_fields(&self, frame: &mut Frame, field_layout: &[Rect]) {
        let fields: [(&str, &str, ScheduleField); 5] = [
            (
                "Payee",
                &self.payee_picker.input.text,
                ScheduleField::Description,
            ),
            (
                "Category",
                &self.category_picker.input.text,
                ScheduleField::Category,
            ),
            ("Amount", &self.amount.text, ScheduleField::Amount),
            (
                "Recurrence",
                &self.recurrence_picker.input.text,
                ScheduleField::Recurrence,
            ),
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

            if is_focused && let Some(input) = self.current_input() {
                let cursor_x = field_layout[i].x + 1 + input.cursor_display_offset() as u16;
                let cursor_y = field_layout[i].y + 1;
                frame.set_cursor_position((cursor_x, cursor_y));
            }
        }
    }
}

impl Modal for ScheduleEditorModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        self.handle_field_key(key)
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

        let title = if self.id.is_some() {
            " Edit Schedule "
        } else {
            " New Schedule "
        };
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
        ])
        .split(inner);

        self.render_fields(frame, &field_layout);

        if self.field_focus == ScheduleField::Description {
            render_picker_suggestions(
                frame,
                &self.payee_picker,
                inner,
                field_layout[0],
                true,
                self.payee_create_selected,
            );
        }
        if self.field_focus == ScheduleField::Category {
            render_picker_suggestions(
                frame,
                &self.category_picker,
                inner,
                field_layout[1],
                true,
                self.category_create_selected,
            );
        }
        if self.field_focus == ScheduleField::Recurrence {
            render_picker_suggestions(
                frame,
                &self.recurrence_picker,
                inner,
                field_layout[3],
                false,
                false,
            );
        }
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
        let modal = ScheduleEditorModal::new(vec!["Food".into()], vec![]);
        assert!(modal.id.is_none());
        assert!(modal.description.is_empty());
        assert!(modal.amount.text.is_empty());
        assert_eq!(modal.recurrence, Recurrence::Once);
        assert_eq!(modal.field_focus, ScheduleField::Description);
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_tab_moves_to_next_field() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        assert_eq!(modal.field_focus, ScheduleField::Description);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::Category);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::Amount);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::Recurrence);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::NextDate);

        modal.handle_key(key(KeyCode::Tab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::Description);
    }

    #[test]
    fn test_backtab_moves_to_prev_field() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.handle_key(key(KeyCode::BackTab), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::NextDate);
    }

    #[test]
    fn test_typing_in_description() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.handle_key(key(KeyCode::Char('R')), &test_state());
        modal.handle_key(key(KeyCode::Char('e')), &test_state());
        modal.handle_key(key(KeyCode::Char('n')), &test_state());
        modal.handle_key(key(KeyCode::Char('t')), &test_state());

        assert_eq!(modal.description, "Rent");
    }

    #[test]
    fn test_typing_in_amount() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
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
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.field_focus = ScheduleField::Amount;
        modal.amount.cursor_pos = 0;

        modal.handle_key(key(KeyCode::Char('a')), &test_state());
        modal.handle_key(key(KeyCode::Char('b')), &test_state());

        assert!(modal.amount.text.is_empty());
    }

    #[test]
    fn test_backspace_removes_char() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.payee_picker.input.text = "Test".into();
        modal.payee_picker.input.cursor_pos = 4;
        modal.description = "Test".into();

        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.payee_picker.input.text, "Tes");
    }

    #[test]
    fn test_enter_on_recurrence_moves_to_next_field() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.field_focus = ScheduleField::Recurrence;

        modal.handle_key(key(KeyCode::Enter), &test_state());
        assert_eq!(modal.field_focus, ScheduleField::NextDate);
    }

    #[test]
    fn test_recurrence_picker_navigation() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.field_focus = ScheduleField::Recurrence;

        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.recurrence_picker.list_state.selected(), Some(1));

        modal.handle_key(key(KeyCode::Up), &test_state());
        assert_eq!(modal.recurrence_picker.list_state.selected(), Some(0));
    }

    #[test]
    fn test_recurrence_picker_select() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.field_focus = ScheduleField::Recurrence;
        modal.recurrence_picker.list_state.select(Some(1));

        modal.handle_key(key(KeyCode::Enter), &test_state());
        assert_eq!(modal.recurrence, Recurrence::all_options()[1]);
        assert_eq!(modal.field_focus, ScheduleField::NextDate);
    }

    #[test]
    fn test_recurrence_escape_closes() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.field_focus = ScheduleField::Recurrence;

        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_enter_saves_schedule() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.description = "Rent".into();
        modal.payee_picker.input.text = "Rent".into();
        modal.amount = TextInput::with_text("1000".into());
        modal.field_focus = ScheduleField::NextDate;

        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(result, ModalResult::Action(Action::SaveSchedule)));
    }

    #[test]
    fn test_to_scheduled_transaction_valid() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.description = "Rent".into();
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
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.description = "Rent".into();
        modal.amount = TextInput::with_text("1000.00".into());
        modal.next_date = TextInput::with_text("2025-01-20".into());
        modal.recurrence = Recurrence::Monthly(1);

        let schedule = modal.to_scheduled_transaction().unwrap();
        assert!(matches!(schedule.recurrence, Recurrence::Monthly(20)));
    }

    #[test]
    fn test_to_scheduled_transaction_invalid_amount() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.description = "Rent".into();
        modal.amount = TextInput::with_text("invalid".into());

        assert!(modal.to_scheduled_transaction().is_none());
    }

    #[test]
    fn test_to_scheduled_transaction_invalid_date() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.description = "Rent".into();
        modal.amount = TextInput::with_text("1000.00".into());
        modal.next_date = TextInput::with_text("invalid".into());

        assert!(modal.to_scheduled_transaction().is_none());
    }

    #[test]
    fn test_to_scheduled_transaction_normalizes_date() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.description = "Rent".into();
        modal.category = "Housing".into();
        modal.amount = TextInput::with_text("1000.00".into());
        modal.next_date = TextInput::with_text("2026-6-1".into());

        let schedule = modal.to_scheduled_transaction().unwrap();
        assert_eq!(schedule.next_date, "2026-06-01");
    }

    #[test]
    fn test_cursor_movement() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.payee_picker.input.text = "Test".into();
        modal.payee_picker.input.cursor_pos = 2;

        modal.handle_key(key(KeyCode::Left), &test_state());
        assert_eq!(modal.payee_picker.input.cursor_pos, 1);

        modal.handle_key(key(KeyCode::Right), &test_state());
        assert_eq!(modal.payee_picker.input.cursor_pos, 2);
    }

    #[test]
    fn test_cursor_boundaries() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.payee_picker.input.text = "Hi".into();
        modal.payee_picker.input.cursor_pos = 0;

        modal.handle_key(key(KeyCode::Left), &test_state());
        assert_eq!(modal.payee_picker.input.cursor_pos, 0);

        modal.payee_picker.input.cursor_pos = 2;
        modal.handle_key(key(KeyCode::Right), &test_state());
        assert_eq!(modal.payee_picker.input.cursor_pos, 2);
    }

    #[test]
    fn test_enter_on_category_fills_selected() {
        let mut modal = ScheduleEditorModal::new(vec!["Food".into(), "Transport".into()], vec![]);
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
        let mut modal = ScheduleEditorModal::new(vec!["Food".into(), "Transport".into()], vec![]);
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
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.handle_key(key(KeyCode::Char('ø')), &test_state());
        modal.handle_key(key(KeyCode::Char('l')), &test_state());
        assert_eq!(modal.payee_picker.input.text, "øl");
        assert_eq!(modal.payee_picker.input.cursor_pos, 2);
    }

    #[test]
    fn test_unicode_backspace_in_description() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.payee_picker.input.text = "æøå".into();
        modal.payee_picker.input.cursor_pos = 3;
        modal.handle_key(key(KeyCode::Backspace), &test_state());
        assert_eq!(modal.payee_picker.input.text, "æø");
        assert_eq!(modal.payee_picker.input.cursor_pos, 2);
    }

    #[test]
    fn test_unicode_cursor_insert_middle() {
        let mut modal = ScheduleEditorModal::new(vec![], vec![]);
        modal.payee_picker.input.text = "æå".into();
        modal.payee_picker.input.cursor_pos = 1;
        modal.handle_key(key(KeyCode::Char('ø')), &test_state());
        assert_eq!(modal.payee_picker.input.text, "æøå");
        assert_eq!(modal.payee_picker.input.cursor_pos, 2);
    }

    #[test]
    fn test_from_transaction_populates_fields() {
        use crate::test_utils::TestTransaction;
        use rust_decimal_macros::dec;

        let transaction = TestTransaction::new()
            .description("Netflix")
            .category("Entertainment")
            .amount(dec!(-15.99))
            .date("2025-01-15")
            .currency("USD")
            .build();

        let modal =
            ScheduleEditorModal::from_transaction(&transaction, vec!["Food".into()], vec![]);

        assert!(modal.id.is_none());
        assert_eq!(modal.description, "Netflix");
        assert_eq!(modal.payee_picker.input.text, "Netflix");
        assert_eq!(modal.category, "Entertainment");
        assert_eq!(modal.amount.text, "-15.99");
        assert_eq!(modal.currency, "USD");
        assert_eq!(modal.next_date.text, "2025-01-15");
        assert!(matches!(modal.recurrence, Recurrence::Monthly(15)));
    }

    #[test]
    fn test_from_transaction_uses_user_category() {
        use crate::test_utils::TestTransaction;
        use rust_decimal_macros::dec;

        let transaction = TestTransaction::new()
            .description("Store")
            .category("original")
            .user_category("Groceries")
            .amount(dec!(-50.00))
            .date("2025-01-10")
            .build();

        let modal = ScheduleEditorModal::from_transaction(&transaction, vec![], vec![]);

        assert_eq!(modal.category, "Groceries");
    }

    #[test]
    fn test_from_transaction_handles_datetime_format() {
        use crate::test_utils::TestTransaction;
        use rust_decimal_macros::dec;

        let transaction = TestTransaction::new()
            .description("Payment")
            .amount(dec!(-100.00))
            .date("2025-01-20T14:30:00")
            .build();

        let modal = ScheduleEditorModal::from_transaction(&transaction, vec![], vec![]);

        assert_eq!(modal.next_date.text, "2025-01-20");
        assert!(matches!(modal.recurrence, Recurrence::Monthly(20)));
    }
}
