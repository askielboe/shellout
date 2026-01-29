use std::time::Instant;

/// Default timeout in seconds for status messages before auto-clearing.
pub const STATUS_MESSAGE_TIMEOUT_SECS: u64 = 3;

/// Status message to display in the footer area.
#[derive(Debug, Clone, Default)]
pub enum StatusMessage {
    #[default]
    None,
    Success {
        message: String,
        timestamp: Instant,
    },
    Error {
        message: String,
        timestamp: Instant,
    },
}

impl StatusMessage {
    /// Create a success status message.
    pub fn success(message: impl Into<String>) -> Self {
        Self::Success {
            message: message.into(),
            timestamp: Instant::now(),
        }
    }

    /// Create an error status message.
    #[allow(dead_code)] // Infrastructure for future error handling
    pub fn error(message: impl Into<String>) -> Self {
        Self::Error {
            message: message.into(),
            timestamp: Instant::now(),
        }
    }

    /// Check if the message has expired based on the given timeout in seconds.
    pub fn is_expired(&self, timeout_secs: u64) -> bool {
        match self {
            Self::None => true,
            Self::Success { timestamp, .. } | Self::Error { timestamp, .. } => {
                timestamp.elapsed().as_secs() >= timeout_secs
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
    fn test_error_message() {
        let msg = StatusMessage::error("Error occurred");
        assert!(!msg.is_expired(3));
        match msg {
            StatusMessage::Error { message, .. } => assert_eq!(message, "Error occurred"),
            _ => panic!("Expected Error variant"),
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
}
