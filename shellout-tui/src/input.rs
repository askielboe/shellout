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

    pub fn with_text(text: String) -> Self {
        let cursor_pos = text.chars().count();
        Self { text, cursor_pos }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod render_tests;
