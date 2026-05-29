
use super::*;

#[test]
fn test_text_input_insert() {
    let mut input = TextInput::new();
    input.handle_key(KeyCode::Char('h'));
    input.handle_key(KeyCode::Char('i'));
    assert_eq!(input.text, "hi");
    assert_eq!(input.cursor_pos, 2);
}

#[test]
fn test_text_input_backspace() {
    let mut input = TextInput::with_text("hello".into());
    input.handle_key(KeyCode::Backspace);
    assert_eq!(input.text, "hell");
    assert_eq!(input.cursor_pos, 4);
}

#[test]
fn test_text_input_cursor_movement() {
    let mut input = TextInput::with_text("hello".into());
    input.handle_key(KeyCode::Left);
    input.handle_key(KeyCode::Left);
    assert_eq!(input.cursor_pos, 3);
    input.handle_key(KeyCode::Home);
    assert_eq!(input.cursor_pos, 0);
}

#[test]
fn test_text_input_insert_middle() {
    let mut input = TextInput::with_text("hllo".into());
    input.cursor_pos = 1;
    input.handle_key(KeyCode::Char('e'));
    assert_eq!(input.text, "hello");
    assert_eq!(input.cursor_pos, 2);
}

#[test]
fn test_text_input_delete() {
    let mut input = TextInput::with_text("hello".into());
    input.cursor_pos = 1;
    input.handle_key(KeyCode::Delete);
    assert_eq!(input.text, "hllo");
    assert_eq!(input.cursor_pos, 1);
}

#[test]
fn test_text_input_end() {
    let mut input = TextInput::with_text("hello".into());
    input.cursor_pos = 0;
    input.handle_key(KeyCode::End);
    assert_eq!(input.cursor_pos, 5);
}

#[test]
fn test_text_input_left_boundary() {
    let mut input = TextInput::new();
    assert!(!input.handle_key(KeyCode::Left));
    assert_eq!(input.cursor_pos, 0);
}

#[test]
fn test_text_input_right_boundary() {
    let mut input = TextInput::with_text("hi".into());
    assert!(!input.handle_key(KeyCode::Right));
    assert_eq!(input.cursor_pos, 2);
}

#[test]
fn test_unicode_insert() {
    let mut input = TextInput::new();
    input.handle_key(KeyCode::Char('æ'));
    input.handle_key(KeyCode::Char('ø'));
    input.handle_key(KeyCode::Char('å'));
    assert_eq!(input.text, "æøå");
    assert_eq!(input.cursor_pos, 3);
}

#[test]
fn test_unicode_backspace() {
    let mut input = TextInput::with_text("æøå".into());
    input.handle_key(KeyCode::Backspace);
    assert_eq!(input.text, "æø");
    assert_eq!(input.cursor_pos, 2);
}

#[test]
fn test_unicode_cursor_movement() {
    let mut input = TextInput::with_text("æøå".into());
    input.handle_key(KeyCode::Left);
    assert_eq!(input.cursor_pos, 2);
    input.handle_key(KeyCode::Char('x'));
    assert_eq!(input.text, "æøxå");
    assert_eq!(input.cursor_pos, 3);
}

#[test]
fn test_unicode_delete() {
    let mut input = TextInput::with_text("æøå".into());
    input.cursor_pos = 1;
    input.handle_key(KeyCode::Delete);
    assert_eq!(input.text, "æå");
    assert_eq!(input.cursor_pos, 1);
}

#[test]
fn test_emoji_insert() {
    let mut input = TextInput::new();
    input.handle_key(KeyCode::Char('🎉'));
    input.handle_key(KeyCode::Char('🚀'));
    assert_eq!(input.text, "🎉🚀");
    assert_eq!(input.cursor_pos, 2);
}

#[test]
fn test_emoji_backspace() {
    let mut input = TextInput::with_text("🎉🚀".into());
    input.handle_key(KeyCode::Backspace);
    assert_eq!(input.text, "🎉");
    assert_eq!(input.cursor_pos, 1);
}

#[test]
fn test_mixed_ascii_unicode() {
    let mut input = TextInput::new();
    input.handle_key(KeyCode::Char('a'));
    input.handle_key(KeyCode::Char('æ'));
    input.handle_key(KeyCode::Char('🎉'));
    input.handle_key(KeyCode::Char('b'));
    assert_eq!(input.text, "aæ🎉b");
    assert_eq!(input.cursor_pos, 4);

    input.handle_key(KeyCode::Left);
    input.handle_key(KeyCode::Left);
    input.handle_key(KeyCode::Backspace);
    assert_eq!(input.text, "a🎉b");
    assert_eq!(input.cursor_pos, 1);
}
