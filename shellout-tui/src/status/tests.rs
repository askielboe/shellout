
use super::*;
use std::thread::sleep;
use std::time::Duration;

#[test]
fn test_success_message() {
    let msg = StatusMessage::success("Test message");
    assert!(!msg.is_expired(3));
    match msg {
        StatusMessage::Success { message, .. } => assert_eq!(message, "Test message"),
        _ => panic!("Expected Success variant"),
    }
}

#[test]
fn test_none_is_always_expired() {
    let msg = StatusMessage::None;
    assert!(msg.is_expired(0));
    assert!(msg.is_expired(100));
}

#[test]
fn test_message_expiry() {
    let msg = StatusMessage::success("Test");
    assert!(!msg.is_expired(1));
    sleep(Duration::from_millis(1100));
    assert!(msg.is_expired(1));
}

#[test]
fn test_default_is_none() {
    let msg = StatusMessage::default();
    assert!(matches!(msg, StatusMessage::None));
}
