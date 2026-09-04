use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style, Stylize},
    widgets::Paragraph,
};

use crate::action::Action;
use crate::input::TextInput;
use crate::state::AppState;

use super::{ModalResult, render_popup_frame};

#[derive(Clone, Debug, PartialEq)]
pub enum TextEditorKind {
    Header,
    Category,
    RenameHeader(String),
    RenameCategory(String),
    RenamePayee(String),
    RenameSchedulePayee(String),
    EditNote(String, String),
}

pub struct TextEditorModal {
    pub input: TextInput,
    pub kind: TextEditorKind,
}

impl TextEditorModal {
    pub fn new(kind: TextEditorKind) -> Self {
        let mut input = TextInput::new();
        match &kind {
            TextEditorKind::RenameHeader(old)
            | TextEditorKind::RenameCategory(old)
            | TextEditorKind::RenamePayee(old)
            | TextEditorKind::RenameSchedulePayee(old) => {
                input.text = old.clone();
                input.cursor_pos = old.chars().count();
            }
            TextEditorKind::EditNote(_, current) => {
                input.text = current.clone();
                input.cursor_pos = current.chars().count();
            }
            _ => {}
        }
        Self { input, kind }
    }

    fn title(&self) -> &'static str {
        match self.kind {
            TextEditorKind::Header => " New Header ",
            TextEditorKind::Category => " New Category ",
            TextEditorKind::RenameHeader(_) => " Rename Header ",
            TextEditorKind::RenameCategory(_) => " Rename Category ",
            TextEditorKind::RenamePayee(_) => " Rename Payee ",
            TextEditorKind::RenameSchedulePayee(_) => " Rename Payee ",
            TextEditorKind::EditNote(_, _) => " Edit Note ",
        }
    }

    fn cursor_offset(&self) -> u16 {
        match self.kind {
            TextEditorKind::Header | TextEditorKind::RenameHeader(_) => 2,
            TextEditorKind::Category
            | TextEditorKind::RenameCategory(_)
            | TextEditorKind::RenamePayee(_)
            | TextEditorKind::RenameSchedulePayee(_)
            | TextEditorKind::EditNote(_, _) => 0,
        }
    }
}

impl TextEditorModal {
    pub(crate) fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Enter => {
                if self.input.text.is_empty() {
                    match &self.kind {
                        TextEditorKind::EditNote(id, _) => {
                            ModalResult::Action(Action::SetNote(id.clone(), None))
                        }
                        _ => ModalResult::Close,
                    }
                } else {
                    let action = match &self.kind {
                        TextEditorKind::Header | TextEditorKind::Category => {
                            Action::ApplyCategory(self.input.text.clone())
                        }
                        TextEditorKind::RenameHeader(old) => {
                            if self.input.text == *old {
                                return ModalResult::Close;
                            }
                            Action::RenameHeader(old.clone(), self.input.text.clone())
                        }
                        TextEditorKind::RenameCategory(old) => {
                            if self.input.text == *old {
                                return ModalResult::Close;
                            }
                            Action::RenameCategory(old.clone(), self.input.text.clone())
                        }
                        TextEditorKind::RenamePayee(old) => {
                            if self.input.text == *old {
                                return ModalResult::Close;
                            }
                            Action::RenamePayee(old.clone(), self.input.text.clone())
                        }
                        TextEditorKind::RenameSchedulePayee(old) => {
                            if self.input.text == *old {
                                return ModalResult::Close;
                            }
                            Action::RenameSchedulePayee(old.clone(), self.input.text.clone())
                        }
                        TextEditorKind::EditNote(id, old) => {
                            if self.input.text == *old {
                                return ModalResult::Close;
                            }
                            Action::SetNote(id.clone(), Some(self.input.text.clone()))
                        }
                    };
                    ModalResult::Action(action)
                }
            }
            _ => {
                if matches!(self.kind, TextEditorKind::EditNote(_, _))
                    && self.input.text.chars().count() >= 500
                    && matches!(key.code, KeyCode::Char(_))
                {
                    return ModalResult::Continue;
                }
                self.input.handle_key(key.code);
                ModalResult::Continue
            }
        }
    }

    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let inner = render_popup_frame(frame, area, 50, 5, self.title(), Color::Cyan);

        let (text, style) = match &self.kind {
            TextEditorKind::Header | TextEditorKind::RenameHeader(_) => (
                format!("= {} =", self.input.text),
                Style::new().bold().fg(Color::Yellow),
            ),
            TextEditorKind::Category
            | TextEditorKind::RenameCategory(_)
            | TextEditorKind::RenamePayee(_)
            | TextEditorKind::RenameSchedulePayee(_)
            | TextEditorKind::EditNote(_, _) => {
                (self.input.text.clone(), Style::new().fg(Color::White))
            }
        };

        let input_text = Paragraph::new(text).style(style);
        frame.render_widget(
            input_text,
            Rect {
                y: inner.y + 1,
                height: 1,
                ..inner
            },
        );

        let cursor_x = inner.x + self.cursor_offset() + self.input.cursor_display_offset() as u16;
        let cursor_y = inner.y + 1;
        frame.set_cursor_position((cursor_x, cursor_y));
    }

    pub(crate) fn help_text(&self) -> &'static str {
        match self.kind {
            TextEditorKind::Header => " Type header name | Enter: add | Esc: cancel",
            TextEditorKind::Category => " Type category name | Enter: add | Esc: cancel",
            TextEditorKind::RenameHeader(_) => " Edit header name | Enter: rename | Esc: cancel",
            TextEditorKind::RenameCategory(_) => {
                " Edit category name | Enter: rename | Esc: cancel"
            }
            TextEditorKind::RenamePayee(_) | TextEditorKind::RenameSchedulePayee(_) => {
                " Edit payee name | Enter: rename | Esc: cancel"
            }
            TextEditorKind::EditNote(_, _) => " Edit note | Enter: save | Esc: cancel",
        }
    }
}

#[cfg(test)]
mod tests;
