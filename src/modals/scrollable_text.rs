use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::Color,
    text::Line,
    widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use crate::state::AppState;

use super::{Modal, ModalResult, render_popup_frame};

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

impl Modal for ScrollableTextModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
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

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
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

    fn handle_mouse_scroll(&mut self, delta: i16) {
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

    fn help_text(&self) -> &'static str {
        self.help
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::text::Line;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::empty())
    }

    fn dummy_state() -> AppState {
        AppState::new(
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            std::path::PathBuf::new(),
        )
    }

    fn make_modal(line_count: usize) -> ScrollableTextModal {
        let lines: Vec<Line<'static>> = (0..line_count)
            .map(|i| Line::from(format!("Line {}", i)))
            .collect();
        ScrollableTextModal::new(lines, " Test ", 50, 20, "test help")
    }

    #[test]
    fn test_new_creates_zero_scroll() {
        let modal = make_modal(10);
        assert_eq!(modal.scroll(), 0);
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = make_modal(10);
        let result = modal.handle_key(key(KeyCode::Esc), &dummy_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_q_closes() {
        let mut modal = make_modal(10);
        let result = modal.handle_key(key(KeyCode::Char('q')), &dummy_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_question_mark_closes() {
        let mut modal = make_modal(10);
        let result = modal.handle_key(key(KeyCode::Char('?')), &dummy_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_j_scrolls_down() {
        let mut modal = make_modal(10);
        modal.handle_key(key(KeyCode::Char('j')), &dummy_state());
        assert_eq!(modal.scroll(), 1);
    }

    #[test]
    fn test_down_arrow_scrolls_down() {
        let mut modal = make_modal(10);
        modal.handle_key(key(KeyCode::Down), &dummy_state());
        assert_eq!(modal.scroll(), 1);
    }

    #[test]
    fn test_k_scrolls_up() {
        let mut modal = make_modal(10);
        modal.set_scroll(5);
        modal.handle_key(key(KeyCode::Char('k')), &dummy_state());
        assert_eq!(modal.scroll(), 4);
    }

    #[test]
    fn test_up_arrow_scrolls_up() {
        let mut modal = make_modal(10);
        modal.set_scroll(5);
        modal.handle_key(key(KeyCode::Up), &dummy_state());
        assert_eq!(modal.scroll(), 4);
    }

    #[test]
    fn test_k_at_top_stays_at_zero() {
        let mut modal = make_modal(10);
        modal.handle_key(key(KeyCode::Char('k')), &dummy_state());
        assert_eq!(modal.scroll(), 0);
    }

    #[test]
    fn test_g_goes_to_top() {
        let mut modal = make_modal(10);
        modal.set_scroll(5);
        modal.handle_key(key(KeyCode::Char('g')), &dummy_state());
        assert_eq!(modal.scroll(), 0);
    }

    #[test]
    fn test_home_goes_to_top() {
        let mut modal = make_modal(10);
        modal.set_scroll(5);
        modal.handle_key(key(KeyCode::Home), &dummy_state());
        assert_eq!(modal.scroll(), 0);
    }

    #[test]
    fn test_shift_g_goes_to_bottom() {
        let mut modal = make_modal(10);
        modal.handle_key(key(KeyCode::Char('G')), &dummy_state());
        assert_eq!(modal.scroll(), 9);
    }

    #[test]
    fn test_end_goes_to_bottom() {
        let mut modal = make_modal(10);
        modal.handle_key(key(KeyCode::End), &dummy_state());
        assert_eq!(modal.scroll(), 9);
    }

    #[test]
    fn test_scroll_stops_at_content_end() {
        let mut modal = make_modal(5);
        for _ in 0..10 {
            modal.handle_key(key(KeyCode::Char('j')), &dummy_state());
        }
        assert_eq!(modal.scroll(), 4);
    }

    #[test]
    fn test_empty_content_handles_navigation() {
        let mut modal = make_modal(0);
        modal.handle_key(key(KeyCode::Char('j')), &dummy_state());
        assert_eq!(modal.scroll(), 0);
        modal.handle_key(key(KeyCode::Char('G')), &dummy_state());
        assert_eq!(modal.scroll(), 0);
    }

    #[test]
    fn test_help_text_returns_configured_value() {
        let modal = ScrollableTextModal::new(vec![], " Test ", 50, 20, "custom help");
        assert_eq!(modal.help_text(), "custom help");
    }
}
