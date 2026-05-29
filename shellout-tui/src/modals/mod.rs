use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style, Stylize},
    widgets::{Block, Borders, Clear, Paragraph},
};

use crate::action::Action;
use crate::state::AppState;

pub enum ModalResult {
    Continue,
    Close,
    Action(Action),
}

pub trait Modal {
    fn handle_key(&mut self, key: KeyEvent, state: &AppState) -> ModalResult;
    fn handle_mouse_scroll(&mut self, _delta: i16) {}
    fn render(&mut self, frame: &mut Frame, area: Rect, state: &AppState);
    fn help_text(&self) -> &'static str;
}

pub fn render_popup_frame(
    frame: &mut Frame,
    area: Rect,
    width: u16,
    height: u16,
    title: &str,
    border_color: Color,
) -> Rect {
    render_popup_frame_at(
        frame,
        area,
        width,
        height,
        title,
        border_color,
        (area.height - height.min(area.height.saturating_sub(4))) / 2,
    )
}

pub fn render_popup_frame_top(
    frame: &mut Frame,
    area: Rect,
    width: u16,
    height: u16,
    title: &str,
    border_color: Color,
) -> Rect {
    render_popup_frame_at(frame, area, width, height, title, border_color, 2)
}

fn render_popup_frame_at(
    frame: &mut Frame,
    area: Rect,
    width: u16,
    height: u16,
    title: &str,
    border_color: Color,
    y: u16,
) -> Rect {
    let popup_width = width.min(area.width.saturating_sub(4));
    let popup_height = height.min(area.height.saturating_sub(4));

    let popup_area = Rect {
        x: (area.width - popup_width) / 2,
        y: y.min(area.height.saturating_sub(popup_height)),
        width: popup_width,
        height: popup_height,
    };

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(border_color))
        .title(title)
        .title_style(Style::new().bold().fg(border_color));

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    inner
}

pub struct OptionPickerModal<F>
where
    F: Fn(usize) -> Action,
{
    selected: usize,
    options: &'static [&'static str],
    title: String,
    color: Color,
    width: u16,
    height: u16,
    make_action: F,
    help: &'static str,
}

impl<F> OptionPickerModal<F>
where
    F: Fn(usize) -> Action,
{
    pub fn new(
        options: &'static [&'static str],
        title: String,
        color: Color,
        width: u16,
        height: u16,
        help: &'static str,
        make_action: F,
    ) -> Self {
        Self {
            selected: 0,
            options,
            title,
            color,
            width,
            height,
            make_action,
            help,
        }
    }

    fn next(&mut self) {
        if self.selected + 1 < self.options.len() {
            self.selected += 1;
        }
    }

    fn previous(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    #[cfg(test)]
    pub fn selected(&self) -> usize {
        self.selected
    }

    #[cfg(test)]
    pub fn set_selected(&mut self, selected: usize) {
        self.selected = selected;
    }
}

impl<F> Modal for OptionPickerModal<F>
where
    F: Fn(usize) -> Action,
{
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Up | KeyCode::Char('k') => {
                self.previous();
                ModalResult::Continue
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.next();
                ModalResult::Continue
            }
            KeyCode::Char(c) if c.is_ascii_digit() => {
                let idx = c
                    .to_digit(10)
                    .expect("is_ascii_digit guard ensures valid digit")
                    as usize;
                if idx >= 1 && idx <= self.options.len() {
                    return ModalResult::Action((self.make_action)(idx - 1));
                }
                ModalResult::Continue
            }
            KeyCode::Enter => ModalResult::Action((self.make_action)(self.selected)),
            _ => ModalResult::Continue,
        }
    }

    fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let inner = render_popup_frame(
            frame,
            area,
            self.width,
            self.height,
            &self.title,
            self.color,
        );

        for (i, label) in self.options.iter().enumerate() {
            let style = if i == self.selected {
                Style::new()
                    .fg(Color::Black)
                    .bg(self.color)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(Color::White)
            };

            let text = format!(" {}. {} ", i + 1, label);
            frame.render_widget(
                Paragraph::new(text).style(style),
                Rect {
                    x: inner.x,
                    y: inner.y + i as u16,
                    width: inner.width,
                    height: 1,
                },
            );
        }
    }

    fn help_text(&self) -> &'static str {
        self.help
    }
}

pub mod budget_editor;
pub mod bulk_budget_picker;
pub mod category_delete_picker;
pub mod category_picker;
pub mod confirm;
pub mod help;
pub mod schedule_editor;
pub mod scrollable_text;
pub mod similar_transactions;
pub mod target_editor;
pub mod text_editor;
pub mod transaction_matcher;

pub use budget_editor::BudgetEditorModal;
pub use bulk_budget_picker::BulkBudgetPickerModal;
pub use category_delete_picker::CategoryDeletePickerModal;
pub use category_picker::CategoryPickerModal;
pub use confirm::ConfirmModal;
pub use help::{budget_help, keybindings_help};
pub use schedule_editor::ScheduleEditorModal;
pub use scrollable_text::ScrollableTextModal;
pub use similar_transactions::SimilarTransactionsModal;
pub use target_editor::TargetEditorModal;
pub use text_editor::{TextEditorKind, TextEditorModal};
pub use transaction_matcher::TransactionMatcherModal;
