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
}

impl StatusMessage {
    /// Create a success status message.
    pub fn success(message: impl Into<String>) -> Self {
        Self::Success {
            message: message.into(),
            timestamp: Instant::now(),
        }
    }

    /// Check if the message has expired based on the given timeout in seconds.
    pub fn is_expired(&self, timeout_secs: u64) -> bool {
        match self {
            Self::None => true,
            Self::Success { timestamp, .. } => timestamp.elapsed().as_secs() >= timeout_secs,
        }
    }
}

#[cfg(test)]
mod tests;
