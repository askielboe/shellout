use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::Color,
    text::Line,
    widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use crate::state::AppState;

use super::{ModalResult, render_popup_frame};

pub struct ScrollableTextModal {
    lines: Vec<Line<'static>>,
    scroll: usize,
    title: &'static str,
    width: u16,
    height: u16,
    help: &'static str,
}

impl ScrollableTextModal {
    pub fn new(
        lines: Vec<Line<'static>>,
        title: &'static str,
        width: u16,
        height: u16,
        help: &'static str,
    ) -> Self {
        Self {
            lines,
            scroll: 0,
            title,
            width,
            height,
            help,
        }
    }

    fn content_height(&self) -> usize {
        self.lines.len()
    }

    #[cfg(test)]
    pub fn scroll(&self) -> usize {
        self.scroll
    }

    #[cfg(test)]
    pub fn set_scroll(&mut self, scroll: usize) {
        self.scroll = scroll;
    }
}

impl ScrollableTextModal {
    pub(crate) fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        let content_height = self.content_height();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') => ModalResult::Close,
            KeyCode::Char('j') | KeyCode::Down => {
                if self.scroll + 1 < content_height {
                    self.scroll += 1;
                }
                ModalResult::Continue
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.scroll = self.scroll.saturating_sub(1);
                ModalResult::Continue
            }
            KeyCode::Char('g') | KeyCode::Home => {
                self.scroll = 0;
                ModalResult::Continue
            }
            KeyCode::Char('G') | KeyCode::End => {
                self.scroll = content_height.saturating_sub(1);
                ModalResult::Continue
            }
            _ => ModalResult::Continue,
        }
    }

    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let inner = render_popup_frame(
            frame,
            area,
            self.width,
            self.height,
            self.title,
            Color::Cyan,
        );

        let content_height = self.lines.len();

        let para = Paragraph::new(self.lines.clone()).scroll((self.scroll as u16, 0));

        frame.render_widget(para, inner);

        if content_height > inner.height as usize {
            let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None);
            let mut scrollbar_state = ScrollbarState::new(content_height).position(self.scroll);
            frame.render_stateful_widget(
                scrollbar,
                inner.inner(ratatui::layout::Margin {
                    vertical: 1,
                    horizontal: 0,
                }),
                &mut scrollbar_state,
            );
        }
    }

    pub(crate) fn handle_mouse_scroll(&mut self, delta: i16) {
        let content_height = self.content_height();
        let (count, down) = crate::navigation::scroll_direction(delta);
        for _ in 0..count {
            if down {
                if self.scroll + 1 < content_height {
                    self.scroll += 1;
                }
            } else {
                self.scroll = self.scroll.saturating_sub(1);
            }
        }
    }

    pub(crate) fn help_text(&self) -> &'static str {
        self.help
    }
}

#[cfg(test)]
mod tests;
