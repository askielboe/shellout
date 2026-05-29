
use super::*;

#[test]
fn test_text_input_displays_cursor_at_end() {
    let input = TextInput::with_text("hello".into());
    assert_eq!(input.text, "hello");
    assert_eq!(input.cursor_pos, 5);
}

#[test]
fn test_text_input_cursor_byte_index_ascii() {
    let input = TextInput::with_text("hello".into());
    assert_eq!(input.byte_index(0), 0);
    assert_eq!(input.byte_index(3), 3);
    assert_eq!(input.byte_index(5), 5);
}

#[test]
fn test_text_input_cursor_byte_index_unicode() {
    let input = TextInput::with_text("æøå".into());
    assert_eq!(input.byte_index(0), 0);
    assert_eq!(input.byte_index(1), 2);
    assert_eq!(input.byte_index(2), 4);
    assert_eq!(input.byte_index(3), 6);
}

#[test]
fn test_text_input_cursor_byte_index_emoji() {
    let input = TextInput::with_text("🎉🚀".into());
    assert_eq!(input.byte_index(0), 0);
    assert_eq!(input.byte_index(1), 4);
    assert_eq!(input.byte_index(2), 8);
}

#[test]
fn test_text_input_char_count_ascii() {
    let input = TextInput::with_text("hello".into());
    assert_eq!(input.char_count(), 5);
}

#[test]
fn test_text_input_char_count_unicode() {
    let input = TextInput::with_text("æøå".into());
    assert_eq!(input.char_count(), 3);
}

#[test]
fn test_text_input_char_count_emoji() {
    let input = TextInput::with_text("🎉🚀".into());
    assert_eq!(input.char_count(), 2);
}

#[test]
fn test_text_input_empty_state() {
    let input = TextInput::new();
    assert_eq!(input.text, "");
    assert_eq!(input.cursor_pos, 0);
    assert_eq!(input.char_count(), 0);
}
