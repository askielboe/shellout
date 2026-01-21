use crossterm::event::KeyCode;

use crate::utils::display_width_up_to;

#[derive(Default)]
pub struct TextInput {
    pub text: String,
    pub cursor_pos: usize,
}

impl TextInput {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            cursor_pos: 0,
        }
    }

    #[allow(dead_code)]
    pub fn with_text(text: String) -> Self {
        let cursor_pos = text.chars().count();
        Self { text, cursor_pos }
    }

    pub(crate) fn char_count(&self) -> usize {
        self.text.chars().count()
    }

    pub(crate) fn byte_index(&self, char_pos: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_pos)
            .map(|(i, _)| i)
            .unwrap_or(self.text.len())
    }

    pub fn cursor_display_offset(&self) -> usize {
        display_width_up_to(&self.text, self.cursor_pos)
    }

    pub fn handle_key(&mut self, key: KeyCode) -> bool {
        match key {
            KeyCode::Left => {
                if self.cursor_pos > 0 {
                    self.cursor_pos -= 1;
                    true
                } else {
                    false
                }
            }
            KeyCode::Right => {
                if self.cursor_pos < self.char_count() {
                    self.cursor_pos += 1;
                    true
                } else {
                    false
                }
            }
            KeyCode::Backspace => {
                if self.cursor_pos > 0 {
                    let byte_idx = self.byte_index(self.cursor_pos - 1);
                    self.text.remove(byte_idx);
                    self.cursor_pos -= 1;
                    true
                } else {
                    false
                }
            }
            KeyCode::Delete => {
                if self.cursor_pos < self.char_count() {
                    let byte_idx = self.byte_index(self.cursor_pos);
                    self.text.remove(byte_idx);
                    true
                } else {
                    false
                }
            }
            KeyCode::Home => {
                self.cursor_pos = 0;
                true
            }
            KeyCode::End => {
                self.cursor_pos = self.char_count();
                true
            }
            KeyCode::Char(c) => {
                let byte_idx = self.byte_index(self.cursor_pos);
                self.text.insert(byte_idx, c);
                self.cursor_pos += 1;
                true
            }
            _ => false,
        }
    }

    #[allow(dead_code)]
    pub fn handle_key_filtered(&mut self, key: KeyCode, filter: fn(char) -> bool) -> bool {
        if let KeyCode::Char(c) = key {
            if !filter(c) {
                return false;
            }
        }
        self.handle_key(key)
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor_pos = 0;
    }
}

#[cfg(test)]
mod tests {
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
    fn test_filtered_input() {
        let mut input = TextInput::new();
        input.handle_key_filtered(KeyCode::Char('1'), |c| c.is_ascii_digit());
        input.handle_key_filtered(KeyCode::Char('a'), |c| c.is_ascii_digit());
        input.handle_key_filtered(KeyCode::Char('2'), |c| c.is_ascii_digit());
        assert_eq!(input.text, "12");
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
    fn test_text_input_clear() {
        let mut input = TextInput::with_text("hello".into());
        input.clear();
        assert_eq!(input.text, "");
        assert_eq!(input.cursor_pos, 0);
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
    fn test_filtered_backspace_still_works() {
        let mut input = TextInput::with_text("123".into());
        input.handle_key_filtered(KeyCode::Backspace, |c| c.is_ascii_digit());
        assert_eq!(input.text, "12");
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
}

#[cfg(test)]
mod render_tests {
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
}
