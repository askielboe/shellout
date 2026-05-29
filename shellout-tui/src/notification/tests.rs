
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
