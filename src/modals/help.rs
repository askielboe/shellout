use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use crate::state::AppState;

use super::{Modal, ModalResult, render_popup_frame};

pub struct HelpModal {
    scroll: usize,
}

impl HelpModal {
    pub fn new() -> Self {
        Self { scroll: 0 }
    }

    fn content_height() -> usize {
        Self::build_help_lines().len()
    }

    fn build_help_lines() -> Vec<Line<'static>> {
        let mut lines = Vec::new();
        let header_style = Style::new().bold().fg(Color::Cyan);
        let key_style = Style::new().fg(Color::Yellow);
        let desc_style = Style::new().fg(Color::White);

        let add_header = |lines: &mut Vec<Line<'static>>, text: &'static str| {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(text, header_style)));
            lines.push(Line::from(Span::styled(
                "─".repeat(text.len()),
                Style::new().fg(Color::DarkGray),
            )));
        };

        let add_key = |lines: &mut Vec<Line<'static>>, key: &'static str, desc: &'static str| {
            lines.push(Line::from(vec![
                Span::styled(format!("{:>12}", key), key_style),
                Span::raw("  "),
                Span::styled(desc, desc_style),
            ]));
        };

        add_header(&mut lines, "Global");
        add_key(&mut lines, "q", "Quit");
        add_key(&mut lines, "Esc", "Close panel/modal");
        add_key(&mut lines, "Tab", "Switch focus between panels");
        add_key(&mut lines, "Ctrl+e", "Toggle account panel");
        add_key(
            &mut lines,
            "Ctrl+1/2/3/4",
            "Switch to All/Budget/Schedule/Settings",
        );
        add_key(&mut lines, "h/l", "Focus left/right panels");
        add_key(&mut lines, "?", "Show this help");
        add_key(&mut lines, "u", "Undo last change");
        add_key(&mut lines, "Ctrl+r", "Redo last undone change");
        add_key(&mut lines, "Ctrl+o", "Jump back (navigation history)");
        add_key(&mut lines, "Ctrl+i", "Jump forward (navigation history)");

        add_header(&mut lines, "Account Panel");
        add_key(&mut lines, "j/k", "Navigate up/down");
        add_key(&mut lines, "J/K", "Move account up/down in list");
        add_key(&mut lines, "Enter", "Select account/budget/schedule");
        add_key(&mut lines, "a", "Archive/unarchive account");

        add_header(&mut lines, "Transaction View");
        add_key(&mut lines, "j/k", "Navigate up/down");
        add_key(&mut lines, "Ctrl+d/u", "Half-page down/up");
        add_key(&mut lines, "PgDn/PgUp", "Page down/up");
        add_key(&mut lines, "gg/G", "Go to first/last transaction");
        add_key(&mut lines, "Home/End", "Go to first/last transaction");
        add_key(&mut lines, "zz", "Center view on selection");
        add_key(&mut lines, "/ or -", "Search transactions");
        add_key(&mut lines, "s", "Find similar transactions");
        add_key(&mut lines, "S", "Make recurring (create schedule)");
        add_key(&mut lines, "c", "Change category");
        add_key(&mut lines, "r", "Rename payee");
        add_key(&mut lines, "Space", "Toggle cleared status (✓)");
        add_key(&mut lines, "m", "Toggle next month (→)");
        add_key(&mut lines, "v", "Toggle visual selection mode");
        add_key(&mut lines, "H", "Hide/show cleared transactions");
        add_key(&mut lines, "R", "Start reconciliation");

        add_header(&mut lines, "Budget View");
        add_key(&mut lines, "j/k", "Navigate up/down categories");
        add_key(&mut lines, "Ctrl+d/u", "Half-page down/up");
        add_key(&mut lines, "J/K", "Move category/header up/down");
        add_key(&mut lines, "←/→", "Navigate between months");
        add_key(&mut lines, ".", "Go to current month");
        add_key(&mut lines, "zz", "Center view on selection");
        add_key(&mut lines, "/", "Search categories");
        add_key(&mut lines, "b", "Set monthly budget");
        add_key(&mut lines, "B", "Bulk budget assignment");
        add_key(&mut lines, "t", "Set savings target");
        add_key(&mut lines, "n", "Add new category");
        add_key(&mut lines, "N", "Add new header");
        add_key(&mut lines, "r", "Rename category");
        add_key(&mut lines, "x", "Delete selected header/category");
        add_key(&mut lines, "H", "Toggle category hidden");
        add_key(&mut lines, "I", "Toggle category ignored");
        add_key(&mut lines, "O", "Toggle category rollover");
        add_key(&mut lines, "Enter", "Fold/unfold header or show details");

        add_header(&mut lines, "Schedule View");
        add_key(&mut lines, "j/k", "Navigate up/down");
        add_key(&mut lines, "zz", "Center view on selection");
        add_key(&mut lines, "n", "Add new scheduled transaction");
        add_key(&mut lines, "e", "Edit selected schedule");
        add_key(&mut lines, "x", "Delete selected schedule");
        add_key(&mut lines, "m", "Match transaction to schedule");
        add_key(&mut lines, "r", "Rename schedule payee");
        add_key(&mut lines, "Enter", "Create schedule from suggestion");
        add_key(&mut lines, "I", "Ignore suggestion");

        lines.push(Line::from(""));

        lines
    }
}

impl Modal for HelpModal {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        let content_height = Self::content_height();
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
        let inner = render_popup_frame(frame, area, 50, 35, " Keybindings ", Color::Cyan);

        let lines = Self::build_help_lines();
        let content_height = lines.len();

        let para = Paragraph::new(lines).scroll((self.scroll as u16, 0));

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
        let content_height = Self::content_height();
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
        " Esc/q/?: close"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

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

    #[test]
    fn test_new_creates_zero_scroll() {
        let modal = HelpModal::new();
        assert_eq!(modal.scroll, 0);
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = HelpModal::new();
        let result = modal.handle_key(key(KeyCode::Esc), &dummy_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_q_closes() {
        let mut modal = HelpModal::new();
        let result = modal.handle_key(key(KeyCode::Char('q')), &dummy_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_question_mark_closes() {
        let mut modal = HelpModal::new();
        let result = modal.handle_key(key(KeyCode::Char('?')), &dummy_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_j_scrolls_down() {
        let mut modal = HelpModal::new();
        modal.handle_key(key(KeyCode::Char('j')), &dummy_state());
        assert_eq!(modal.scroll, 1);
    }

    #[test]
    fn test_k_scrolls_up() {
        let mut modal = HelpModal::new();
        modal.scroll = 5;
        modal.handle_key(key(KeyCode::Char('k')), &dummy_state());
        assert_eq!(modal.scroll, 4);
    }

    #[test]
    fn test_k_at_top_stays_at_zero() {
        let mut modal = HelpModal::new();
        modal.handle_key(key(KeyCode::Char('k')), &dummy_state());
        assert_eq!(modal.scroll, 0);
    }

    #[test]
    fn test_g_goes_to_top() {
        let mut modal = HelpModal::new();
        modal.scroll = 10;
        modal.handle_key(key(KeyCode::Char('g')), &dummy_state());
        assert_eq!(modal.scroll, 0);
    }

    #[test]
    fn test_shift_g_goes_to_bottom() {
        let mut modal = HelpModal::new();
        modal.handle_key(key(KeyCode::Char('G')), &dummy_state());
        let content_height = HelpModal::content_height();
        assert_eq!(modal.scroll, content_height.saturating_sub(1));
    }

    #[test]
    fn test_down_arrow_scrolls() {
        let mut modal = HelpModal::new();
        modal.handle_key(key(KeyCode::Down), &dummy_state());
        assert_eq!(modal.scroll, 1);
    }

    #[test]
    fn test_up_arrow_scrolls() {
        let mut modal = HelpModal::new();
        modal.scroll = 3;
        modal.handle_key(key(KeyCode::Up), &dummy_state());
        assert_eq!(modal.scroll, 2);
    }

    #[test]
    fn test_home_goes_to_top() {
        let mut modal = HelpModal::new();
        modal.scroll = 10;
        modal.handle_key(key(KeyCode::Home), &dummy_state());
        assert_eq!(modal.scroll, 0);
    }

    #[test]
    fn test_end_goes_to_bottom() {
        let mut modal = HelpModal::new();
        modal.handle_key(key(KeyCode::End), &dummy_state());
        let content_height = HelpModal::content_height();
        assert_eq!(modal.scroll, content_height.saturating_sub(1));
    }
}
