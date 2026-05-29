use std::fmt::Display;
use std::time::{Duration, Instant};

/// Default TTL for warning notifications (seconds).
const WARNING_TTL_SECS: u64 = 5;
/// Default TTL for error notifications (seconds).
const ERROR_TTL_SECS: u64 = 8;
/// Maximum number of notifications visible in the footer.
const MAX_VISIBLE_NOTIFICATIONS: usize = 3;

/// Level of notification severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationLevel {
    Warning,
    Error,
}

impl NotificationLevel {
    /// Returns the default time-to-live for this notification level.
    pub fn default_ttl(&self) -> Duration {
        match self {
            NotificationLevel::Warning => Duration::from_secs(WARNING_TTL_SECS),
            NotificationLevel::Error => Duration::from_secs(ERROR_TTL_SECS),
        }
    }
}

/// A notification to display to the user.
#[derive(Debug, Clone)]
pub struct Notification {
    pub level: NotificationLevel,
    pub message: String,
    pub created_at: Instant,
    pub ttl: Duration,
}

impl Notification {
    /// Creates a new notification with the default TTL for its level.
    pub fn new(level: NotificationLevel, message: impl Into<String>) -> Self {
        Self {
            ttl: level.default_ttl(),
            level,
            message: message.into(),
            created_at: Instant::now(),
        }
    }

    /// Creates a warning notification.
    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(NotificationLevel::Warning, message)
    }

    /// Creates an error notification.
    pub fn error(message: impl Into<String>) -> Self {
        Self::new(NotificationLevel::Error, message)
    }

    /// Creates an error notification with context.
    pub fn error_with_context(context: &str, error: impl Display) -> Self {
        Self::error(format!("{}: {}", context, error))
    }

    /// Returns true if this notification has expired.
    pub fn is_expired(&self) -> bool {
        self.created_at.elapsed() >= self.ttl
    }
}

/// Queue of notifications to display.
#[derive(Debug, Default)]
pub struct NotificationQueue {
    notifications: Vec<Notification>,
    max_visible: usize,
}

impl NotificationQueue {
    /// Creates a new notification queue.
    pub fn new() -> Self {
        Self {
            notifications: Vec::new(),
            max_visible: MAX_VISIBLE_NOTIFICATIONS,
        }
    }

    /// Adds a notification to the queue.
    pub fn push(&mut self, notification: Notification) {
        self.notifications.push(notification);
    }

    /// Removes expired notifications.
    pub fn tick(&mut self) {
        self.notifications.retain(|n| !n.is_expired());
    }

    /// Returns the visible notifications (up to max_visible).
    pub fn visible(&self) -> impl Iterator<Item = &Notification> {
        self.notifications.iter().take(self.max_visible)
    }
}

#[cfg(test)]
mod tests;
