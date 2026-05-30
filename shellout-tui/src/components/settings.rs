use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph},
};

use crate::state::AppState;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SettingKey {
    BudgetStartDate,
    BufferTarget,
    SpiirUsername,
    SpiirPassword,
}

impl SettingKey {
    fn all() -> &'static [SettingKey] {
        &[
            SettingKey::BudgetStartDate,
            SettingKey::BufferTarget,
            SettingKey::SpiirUsername,
            SettingKey::SpiirPassword,
        ]
    }

    fn label(&self) -> &'static str {
        match self {
            SettingKey::BudgetStartDate => "Budget Start Date",
            SettingKey::BufferTarget => "Buffer Target",
            SettingKey::SpiirUsername => "Spiir Username",
            SettingKey::SpiirPassword => "Spiir Password",
        }
    }

    fn input_hint(&self) -> &'static str {
        match self {
            SettingKey::BudgetStartDate => "YYYY-MM-DD",
            SettingKey::BufferTarget => "Amount (e.g. 100000)",
            SettingKey::SpiirUsername => "your email",
            SettingKey::SpiirPassword => "password",
        }
    }

    fn is_secret(&self) -> bool {
        matches!(self, SettingKey::SpiirPassword)
    }
}

pub struct SettingsView {
    pub budget_start_date: Option<String>,
    pub buffer_target: Option<String>,
    pub spiir_username: Option<String>,
    pub spiir_password: Option<String>,
    pub editing: bool,
    pub editing_key: Option<SettingKey>,
    pub input: String,
    pub error_message: Option<String>,
    list_state: ListState,
}

impl SettingsView {
    pub fn new(budget_start_date: Option<String>, buffer_target: Option<String>) -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        Self {
            budget_start_date,
            buffer_target,
            spiir_username: None,
            spiir_password: None,
            editing: false,
            editing_key: None,
            input: String::new(),
            error_message: None,
            list_state,
        }
    }

    /// Populates the Spiir credential fields after startup once the repo has
    /// loaded them from the local config.
    pub fn set_spiir_credentials(&mut self, username: Option<String>, password: Option<String>) {
        self.spiir_username = username;
        self.spiir_password = password;
    }

    pub fn selected_key(&self) -> Option<SettingKey> {
        self.list_state
            .selected()
            .and_then(|i| SettingKey::all().get(i).copied())
    }

    fn get_value(&self, key: SettingKey) -> Option<&String> {
        match key {
            SettingKey::BudgetStartDate => self.budget_start_date.as_ref(),
            SettingKey::BufferTarget => self.buffer_target.as_ref(),
            SettingKey::SpiirUsername => self.spiir_username.as_ref(),
            SettingKey::SpiirPassword => self.spiir_password.as_ref(),
        }
    }

    fn set_value(&mut self, key: SettingKey, value: Option<String>) {
        match key {
            SettingKey::BudgetStartDate => self.budget_start_date = value,
            SettingKey::BufferTarget => self.buffer_target = value,
            SettingKey::SpiirUsername => self.spiir_username = value,
            SettingKey::SpiirPassword => self.spiir_password = value,
        }
    }

    pub fn start_editing(&mut self) {
        if let Some(key) = self.selected_key() {
            self.editing = true;
            self.editing_key = Some(key);
            self.input = self.get_value(key).cloned().unwrap_or_default();
            self.error_message = None;
        }
    }

    pub fn cancel_editing(&mut self) {
        self.editing = false;
        self.editing_key = None;
        self.input.clear();
        self.error_message = None;
    }

    pub fn confirm_editing(&mut self) -> Option<(SettingKey, String)> {
        let key = self.editing_key?;

        let trimmed = self.input.trim();
        if trimmed.is_empty() {
            self.editing = false;
            self.editing_key = None;
            self.set_value(key, None);
            self.input.clear();
            self.error_message = None;
            return Some((key, String::new()));
        }

        if key == SettingKey::BudgetStartDate && !is_valid_date(trimmed) {
            self.error_message = Some("Invalid date format. Use YYYY-MM-DD".to_string());
            return None;
        }

        if key == SettingKey::BufferTarget && !is_valid_positive_number(trimmed) {
            self.error_message = Some("Invalid amount. Enter a positive number".to_string());
            return None;
        }

        self.editing = false;
        self.editing_key = None;
        let value = trimmed.to_string();
        self.set_value(key, Some(value.clone()));
        self.input.clear();
        self.error_message = None;
        Some((key, value))
    }

    pub fn push_char(&mut self, c: char) {
        self.input.push(c);
    }

    pub fn pop_char(&mut self) {
        self.input.pop();
    }

    pub fn clear_value(&mut self) -> Option<(SettingKey, String)> {
        if let Some(key) = self.selected_key() {
            self.set_value(key, None);
            return Some((key, String::new()));
        }
        None
    }

    pub fn move_up(&mut self) {
        if let Some(selected) = self.list_state.selected()
            && selected > 0
        {
            self.list_state.select(Some(selected - 1));
        }
    }

    pub fn move_down(&mut self) {
        if let Some(selected) = self.list_state.selected() {
            let max = SettingKey::all().len().saturating_sub(1);
            if selected < max {
                self.list_state.select(Some(selected + 1));
            }
        }
    }

    pub fn handle_mouse_scroll(&mut self, delta: i16) {
        if delta < 0 {
            self.move_down();
        } else {
            self.move_up();
        }
    }

    pub fn handle_mouse_click(&mut self, row: u16, area: Rect) -> bool {
        let header_offset = 1;
        let content_start = area.y + header_offset;
        if row < content_start {
            return false;
        }
        let relative_row = (row - content_start) as usize;
        if relative_row < SettingKey::all().len() {
            self.list_state.select(Some(relative_row));
            return true;
        }
        false
    }
}

fn is_valid_date(s: &str) -> bool {
    if s.len() != 10 {
        return false;
    }
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 3 {
        return false;
    }
    let year = parts[0].parse::<u32>();
    let month = parts[1].parse::<u32>();
    let day = parts[2].parse::<u32>();

    match (year, month, day) {
        (Ok(y), Ok(m), Ok(d)) => {
            (1900..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)
        }
        _ => false,
    }
}

fn is_valid_positive_number(s: &str) -> bool {
    s.parse::<f64>().is_ok_and(|n| n > 0.0)
}

fn mask_password(s: &str) -> String {
    "•".repeat(s.len().min(20))
}

impl super::Component for SettingsView {
    fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState, focused: bool) {
        let (border_style, border_type) = if focused {
            (Style::new().fg(Color::Cyan), BorderType::Double)
        } else {
            (Style::new().fg(Color::DarkGray), BorderType::Plain)
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(border_type)
            .border_style(border_style)
            .title(" Settings ")
            .title_style(Style::new().bold());

        let inner = block.inner(area);
        frame.render_widget(block, area);

        let settings_count = SettingKey::all().len() as u16;
        let layout = Layout::vertical([
            Constraint::Length(settings_count + 2),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .split(inner);

        if self.editing {
            let key = self.editing_key.unwrap_or(SettingKey::BudgetStartDate);
            let border_color = if self.error_message.is_some() {
                Color::Red
            } else {
                Color::Yellow
            };
            let title = format!(" {} ({}) ", key.label(), key.input_hint());
            let input_block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::new().fg(border_color))
                .title(title);

            let input_area = input_block.inner(layout[0]);
            frame.render_widget(input_block, layout[0]);

            let display_input = if key.is_secret() {
                mask_password(&self.input)
            } else {
                self.input.clone()
            };

            let cursor_line = Line::from(vec![
                Span::raw(display_input),
                Span::styled(
                    "│",
                    Style::new()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::SLOW_BLINK),
                ),
            ]);
            frame.render_widget(Paragraph::new(cursor_line), input_area);
        } else {
            let items: Vec<ListItem> = SettingKey::all()
                .iter()
                .map(|key| {
                    let value = self.get_value(*key);
                    let display_value = match value {
                        Some(v) if key.is_secret() => mask_password(v),
                        Some(v) => v.clone(),
                        None => "Not set".to_string(),
                    };
                    let value_style = if value.is_some() {
                        Style::new().fg(Color::Green)
                    } else {
                        Style::new().fg(Color::DarkGray)
                    };

                    ListItem::new(Line::from(vec![
                        Span::styled(format!("{}: ", key.label()), Style::new().bold()),
                        Span::styled(display_value, value_style),
                    ]))
                })
                .collect();

            let list = List::new(items)
                .highlight_style(
                    Style::new()
                        .add_modifier(Modifier::REVERSED)
                        .fg(Color::Cyan),
                )
                .highlight_symbol("> ");

            frame.render_stateful_widget(list, layout[0], &mut self.list_state);
        }

        if let Some(ref error) = self.error_message {
            let error_text = Paragraph::new(error.as_str()).style(Style::new().fg(Color::Red));
            frame.render_widget(error_text, layout[1]);
        }

        let help_text = if self.editing {
            "Enter: confirm | Esc: cancel | Backspace: delete"
        } else {
            match self.selected_key() {
                Some(SettingKey::BudgetStartDate) => {
                    "Enter: edit | x: clear | Transactions before this date excluded from budget"
                }
                Some(SettingKey::BufferTarget) => {
                    "Enter: edit | x: clear | Net worth target for buffer progress bar"
                }
                Some(SettingKey::SpiirUsername) => {
                    "Enter: edit | x: clear | Email for Spiir bank sync"
                }
                Some(SettingKey::SpiirPassword) => {
                    "Enter: edit | x: clear | Password for Spiir | Ctrl+S: sync now"
                }
                None => "j/k: navigate | Enter: edit | x: clear",
            }
        };

        let help = Paragraph::new(help_text).style(Style::new().fg(Color::DarkGray));
        frame.render_widget(help, layout[2]);
    }
}

#[cfg(test)]
mod tests;
