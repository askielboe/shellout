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
mod tests {
    use super::*;
    use std::thread::sleep;

    #[test]
    fn test_notification_level_default_ttl() {
        assert_eq!(
            NotificationLevel::Warning.default_ttl(),
            Duration::from_secs(WARNING_TTL_SECS)
        );
        assert_eq!(
            NotificationLevel::Error.default_ttl(),
            Duration::from_secs(ERROR_TTL_SECS)
        );
    }

    #[test]
    fn test_notification_new() {
        let n = Notification::new(NotificationLevel::Warning, "test message");
        assert_eq!(n.level, NotificationLevel::Warning);
        assert_eq!(n.message, "test message");
        assert_eq!(n.ttl, Duration::from_secs(WARNING_TTL_SECS));
    }

    #[test]
    fn test_notification_constructors() {
        let warning = Notification::warning("warning msg");
        assert_eq!(warning.level, NotificationLevel::Warning);

        let error = Notification::error("error msg");
        assert_eq!(error.level, NotificationLevel::Error);
    }

    #[test]
    fn test_notification_error_with_context() {
        let n = Notification::error_with_context("Failed to save", "disk full");
        assert_eq!(n.level, NotificationLevel::Error);
        assert_eq!(n.message, "Failed to save: disk full");
    }

    #[test]
    fn test_notification_is_expired() {
        let mut n = Notification::new(NotificationLevel::Warning, "test");
        n.ttl = Duration::from_millis(10);
        assert!(!n.is_expired());
        sleep(Duration::from_millis(15));
        assert!(n.is_expired());
    }

    #[test]
    fn test_notification_queue_push_and_visible() {
        let mut queue = NotificationQueue::new();
        assert_eq!(queue.visible().count(), 0);

        queue.push(Notification::warning("msg1"));
        queue.push(Notification::warning("msg2"));
        assert_eq!(queue.visible().count(), 2);

        let visible: Vec<_> = queue.visible().collect();
        assert_eq!(visible.len(), 2);
    }

    #[test]
    fn test_notification_queue_max_visible() {
        let mut queue = NotificationQueue::new();
        for i in 0..5 {
            queue.push(Notification::warning(format!("msg{}", i)));
        }

        let visible: Vec<_> = queue.visible().collect();
        assert_eq!(visible.len(), MAX_VISIBLE_NOTIFICATIONS);
    }

    #[test]
    fn test_notification_queue_tick_removes_expired() {
        let mut queue = NotificationQueue::new();
        let mut n = Notification::warning("will expire");
        n.ttl = Duration::from_millis(10);
        queue.push(n);
        queue.push(Notification::warning("will stay"));

        sleep(Duration::from_millis(15));
        queue.tick();

        let visible: Vec<_> = queue.visible().collect();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].message, "will stay");
    }
}
