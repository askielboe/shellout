use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
};

use crate::sync::{SyncStatus, format_relative_time};

pub struct Footer;

impl Footer {
    #[allow(dead_code)]
    pub fn render(frame: &mut Frame, area: Rect, help_text: &str) {
        Self::render_with_sync(frame, area, help_text, None);
    }

    pub fn render_with_sync(
        frame: &mut Frame,
        area: Rect,
        help_text: &str,
        sync_status: Option<&SyncStatus>,
    ) {
        let sync_width = if sync_status.is_some() { 20 } else { 0 };

        let chunks =
            Layout::horizontal([Constraint::Min(0), Constraint::Length(sync_width)]).split(area);

        let help = Line::from(help_text).style(Style::new().fg(Color::Gray));
        frame.render_widget(help, chunks[0]);

        if let Some(status) = sync_status {
            let sync_line = Self::format_sync_status(status);
            frame.render_widget(sync_line, chunks[1]);
        }
    }

    fn format_sync_status(status: &SyncStatus) -> Line<'static> {
        match status {
            SyncStatus::Idle => Line::from(vec![
                Span::styled("Not synced ", Style::new().fg(Color::DarkGray)),
                Span::styled("○", Style::new().fg(Color::DarkGray)),
            ])
            .alignment(Alignment::Right),
            SyncStatus::Syncing { started } => {
                let spinners = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
                let elapsed_ms = started.elapsed().as_millis();
                let idx = (elapsed_ms / 80) as usize % spinners.len();
                Line::from(vec![
                    Span::styled("Syncing... ", Style::new().fg(Color::Yellow)),
                    Span::styled(spinners[idx], Style::new().fg(Color::Yellow)),
                ])
                .alignment(Alignment::Right)
            }
            SyncStatus::Success {
                timestamp,
                imported,
                ..
            } => {
                let time_str = format_relative_time(*timestamp);
                let detail = if *imported > 0 {
                    format!("+{} ", imported)
                } else {
                    String::new()
                };
                Line::from(vec![
                    Span::styled(
                        format!("{}{}", detail, time_str),
                        Style::new().fg(Color::DarkGray),
                    ),
                    Span::styled(" ●", Style::new().fg(Color::Green)),
                ])
                .alignment(Alignment::Right)
            }
            SyncStatus::Error { .. } => Line::from(vec![
                Span::styled("Sync failed ", Style::new().fg(Color::Red)),
                Span::styled("●", Style::new().fg(Color::Red)),
            ])
            .alignment(Alignment::Right),
        }
    }
}
