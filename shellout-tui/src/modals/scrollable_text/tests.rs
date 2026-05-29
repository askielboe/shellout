
use super::*;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::Line;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::empty())
}

fn dummy_state() -> AppState {
    crate::app::dummy_state()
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
