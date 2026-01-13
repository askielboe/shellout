use ratatui::{
    layout::Rect,
    style::{Color, Style},
    text::Text,
    Frame,
};

pub struct Footer;

impl Footer {
    pub fn render(frame: &mut Frame, area: Rect, help_text: &str) {
        let footer = Text::raw(help_text).style(Style::new().fg(Color::DarkGray));
        frame.render_widget(footer, area);
    }
}
