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
use crate::state::AppState;

use super::{Modal, ModalResult};

#[derive(Clone, Copy, PartialEq)]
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
            ScheduleField::Description => self.category_picker.input.text.len(),
            ScheduleField::Category => self.amount.len(),
            ScheduleField::Amount => self.next_date.len(),
            ScheduleField::NextDate => 0,
            ScheduleField::Recurrence => self.description.len(),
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
            ScheduleField::Category => self.description.len(),
            ScheduleField::Amount => self.category_picker.input.text.len(),
            ScheduleField::NextDate => self.amount.len(),
            ScheduleField::Recurrence => self.next_date.len(),
        };
        self.field_focus = match self.field_focus {
            ScheduleField::Description => ScheduleField::Recurrence,
            ScheduleField::Category => ScheduleField::Description,
            ScheduleField::Amount => ScheduleField::Category,
            ScheduleField::NextDate => ScheduleField::Amount,
            ScheduleField::Recurrence => ScheduleField::NextDate,
        };
    }

    pub fn to_scheduled_transaction(&self) -> Option<ScheduledTransaction> {
        let amount: Decimal = self.amount.parse().ok()?;
        let id = self.id.clone().unwrap_or_else(|| {
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            self.description.hash(&mut hasher);
            self.next_date.hash(&mut hasher);
            amount.to_string().hash(&mut hasher);
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0).hash(&mut hasher);
            format!("sched_{:016x}", hasher.finish())
        });

        Some(ScheduledTransaction {
            id,
            description: self.description.clone(),
            category: self.category.clone(),
            amount,
            currency: self.currency.clone(),
            recurrence: self.recurrence,
            next_date: self.next_date.clone(),
            created_at: chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        })
    }
}

impl Modal for ScheduleEditorModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        if self.recurrence_picker_open {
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
        } else {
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
                KeyCode::Enter if self.field_focus == ScheduleField::Recurrence => {
                    self.recurrence_picker_open = true;
                    ModalResult::Continue
                }
                KeyCode::Enter if self.field_focus == ScheduleField::Category => {
                    self.category = self.category_picker.input_or_selected().to_string();
                    self.next_field();
                    ModalResult::Continue
                }
                KeyCode::Enter => {
                    ModalResult::Action(Action::SaveSchedule)
                }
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
                    let len = self.current_field_value().len();
                    if self.cursor_pos < len {
                        self.cursor_pos += 1;
                    }
                    ModalResult::Continue
                }
                KeyCode::Backspace => {
                    if self.cursor_pos > 0 {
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
                    }
                    ModalResult::Continue
                }
                KeyCode::Char(c) => {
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
                _ => ModalResult::Continue,
            }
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
                let cursor_x = field_layout[i].x + 1 + self.cursor_pos as u16;
                let cursor_y = field_layout[i].y + 1;
                frame.set_cursor_position((cursor_x, cursor_y));
            }
        }

        if self.field_focus == ScheduleField::Category && !self.category_picker.filtered.is_empty() {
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

        let recurrence_border = if self.field_focus == ScheduleField::Recurrence {
            Style::new().fg(Color::Yellow)
        } else {
            Style::new().fg(Color::DarkGray)
        };
        let recurrence_block = Block::default()
            .borders(Borders::ALL)
            .border_style(recurrence_border)
            .title(" Recurrence (Enter to change) ");
        let recurrence_text = Paragraph::new(self.recurrence.display()).block(recurrence_block);
        frame.render_widget(recurrence_text, field_layout[4]);

        if self.recurrence_picker_open {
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

    fn help_text(&self) -> &'static str {
        " Tab: next field | Enter: save | Esc: cancel"
    }
}
