use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
};

use crate::notification::{Notification, NotificationLevel};
use crate::status::StatusMessage;
use crate::sync::{SyncStatus, format_relative_time};
use crate::utils::truncate;

pub struct Footer;

impl Footer {
    pub fn render_with_sync<'a>(
        frame: &mut Frame,
        area: Rect,
        help_text: &str,
        sync_status: Option<&SyncStatus>,
        notifications: impl Iterator<Item = &'a Notification>,
        status_message: Option<&StatusMessage>,
    ) {
        let sync_width = if sync_status.is_some() { 20 } else { 0 };
        let status_width = Self::status_message_width(status_message);

        let chunks = Layout::horizontal([
            Constraint::Min(0),
            Constraint::Length(status_width),
            Constraint::Length(sync_width),
        ])
        .split(area);

        // Format notifications if any, otherwise show help text
        let notification_spans: Vec<Span> = notifications
            .map(|n| {
                let color = match n.level {
                    NotificationLevel::Warning => Color::Yellow,
                    NotificationLevel::Error => Color::Red,
                };
                Span::styled(format!("{} ", n.message), Style::new().fg(color))
            })
            .collect();

        let left_line = if notification_spans.is_empty() {
            Line::from(help_text).style(Style::new().fg(Color::Gray))
        } else {
            Line::from(notification_spans)
        };

        frame.render_widget(left_line, chunks[0]);

        if let Some(msg) = status_message {
            let status_line = Self::format_status_message(msg);
            frame.render_widget(status_line, chunks[1]);
        }

        if let Some(status) = sync_status {
            let sync_line = Self::format_sync_status(status);
            frame.render_widget(sync_line, chunks[2]);
        }
    }

    fn status_message_width(status_message: Option<&StatusMessage>) -> u16 {
        match status_message {
            Some(StatusMessage::Success { message, .. })
            | Some(StatusMessage::Error { message, .. }) => {
                // Message length + 3 for icon and spaces (e.g., "msg ✓ ")
                (message.len() + 3) as u16
            }
            _ => 0,
        }
    }

    fn format_status_message(status: &StatusMessage) -> Line<'static> {
        match status {
            StatusMessage::Success { message, .. } => Line::from(vec![
                Span::styled(format!("{} ", message), Style::new().fg(Color::Green)),
                Span::styled("✓ ", Style::new().fg(Color::Green)),
            ])
            .alignment(Alignment::Right),
            StatusMessage::Error { message, .. } => {
                let display_msg = truncate(message, 40);
                Line::from(vec![
                    Span::styled(format!("{} ", display_msg), Style::new().fg(Color::Red)),
                    Span::styled("✗ ", Style::new().fg(Color::Red)),
                ])
                .alignment(Alignment::Right)
            }
            StatusMessage::None => Line::default(),
        }
    }

    fn format_sync_status(status: &SyncStatus) -> Line<'static> {
        match status {
            SyncStatus::Idle => Line::from(vec![
                Span::styled("Not synced ", Style::new().fg(Color::DarkGray)),
                Span::styled("○ ", Style::new().fg(Color::DarkGray)),
            ])
            .alignment(Alignment::Right),
            SyncStatus::Syncing { started } => {
                let spinners = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
                let elapsed_ms = started.elapsed().as_millis();
                let idx = (elapsed_ms / 80) as usize % spinners.len();
                Line::from(vec![
                    Span::styled("Syncing... ", Style::new().fg(Color::Yellow)),
                    Span::styled(
                        format!("{} ", spinners[idx]),
                        Style::new().fg(Color::Yellow),
                    ),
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
                        Style::new().fg(Color::Gray),
                    ),
                    Span::styled(" ● ", Style::new().fg(Color::Green)),
                ])
                .alignment(Alignment::Right)
            }
            SyncStatus::Error { message } => {
                let display_msg = truncate(message, 30);
                Line::from(vec![
                    Span::styled(format!("{} ", display_msg), Style::new().fg(Color::Red)),
                    Span::styled("● ", Style::new().fg(Color::Red)),
                ])
                .alignment(Alignment::Right)
            }
        }
    }
}
