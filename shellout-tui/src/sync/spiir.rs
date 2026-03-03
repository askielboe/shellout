use std::time::Instant;

use chrono::{DateTime, Local};

#[derive(Debug, Clone)]
pub enum SyncStatus {
    Idle,
    Syncing {
        started: Instant,
    },
    Success {
        timestamp: DateTime<Local>,
        imported: usize,
    },
    Error {
        message: String,
    },
}

/// Tracks the state of a sync operation (Spiir via server + server changeset pull).
pub struct SyncState {
    pub status: SyncStatus,
    pub last_sync: Option<DateTime<Local>>,
}

impl Default for SyncState {
    fn default() -> Self {
        Self {
            status: SyncStatus::Idle,
            last_sync: None,
        }
    }
}

impl SyncState {
    pub fn with_last_sync(last_sync: Option<DateTime<Local>>) -> Self {
        let status = match last_sync {
            Some(timestamp) => SyncStatus::Success {
                timestamp,
                imported: 0,
            },
            None => SyncStatus::Idle,
        };
        Self { status, last_sync }
    }

    pub fn is_syncing(&self) -> bool {
        matches!(self.status, SyncStatus::Syncing { .. })
    }

    pub fn set_syncing(&mut self) {
        self.status = SyncStatus::Syncing {
            started: Instant::now(),
        };
    }

    pub fn set_success(&mut self, imported: usize) {
        let now = Local::now();
        self.status = SyncStatus::Success {
            timestamp: now,
            imported,
        };
        self.last_sync = Some(now);
    }

    pub fn set_error(&mut self, message: String) {
        self.status = SyncStatus::Error { message };
    }
}

pub fn format_relative_time(timestamp: DateTime<Local>) -> String {
    let now = Local::now();
    let duration = now.signed_duration_since(timestamp);

    if duration.num_seconds() < 60 {
        "just now".to_string()
    } else if duration.num_minutes() < 60 {
        let mins = duration.num_minutes();
        format!("{}m ago", mins)
    } else if duration.num_hours() < 24 {
        let hours = duration.num_hours();
        format!("{}h ago", hours)
    } else {
        let days = duration.num_days();
        format!("{}d ago", days)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_relative_time_just_now() {
        let now = Local::now();
        assert_eq!(format_relative_time(now), "just now");
    }

    #[test]
    fn test_format_relative_time_minutes() {
        let timestamp = Local::now() - chrono::Duration::minutes(5);
        assert_eq!(format_relative_time(timestamp), "5m ago");
    }

    #[test]
    fn test_format_relative_time_hours() {
        let timestamp = Local::now() - chrono::Duration::hours(3);
        assert_eq!(format_relative_time(timestamp), "3h ago");
    }

    #[test]
    fn test_format_relative_time_days() {
        let timestamp = Local::now() - chrono::Duration::days(2);
        assert_eq!(format_relative_time(timestamp), "2d ago");
    }

    #[test]
    fn test_sync_state_default() {
        let state = SyncState::default();
        assert!(matches!(state.status, SyncStatus::Idle));
        assert!(state.last_sync.is_none());
        assert!(!state.is_syncing());
    }

    #[test]
    fn test_sync_state_set_syncing() {
        let mut state = SyncState::with_last_sync(None);
        state.set_syncing();
        assert!(state.is_syncing());
    }

    #[test]
    fn test_sync_state_set_success() {
        let mut state = SyncState::with_last_sync(None);
        state.set_syncing();
        state.set_success(42);
        assert!(!state.is_syncing());
        assert!(state.last_sync.is_some());
        if let SyncStatus::Success { imported, .. } = state.status {
            assert_eq!(imported, 42);
        } else {
            panic!("Expected Success status");
        }
    }

    #[test]
    fn test_sync_state_set_error() {
        let mut state = SyncState::with_last_sync(None);
        state.set_syncing();
        state.set_error("Network error".to_string());
        assert!(!state.is_syncing());
        if let SyncStatus::Error { message } = &state.status {
            assert_eq!(message, "Network error");
        } else {
            panic!("Expected Error status");
        }
    }

    #[test]
    fn test_sync_state_with_last_sync_timestamp() {
        let timestamp = Local::now() - chrono::Duration::hours(1);
        let state = SyncState::with_last_sync(Some(timestamp));
        assert!(matches!(state.status, SyncStatus::Success { .. }));
        assert!(state.last_sync.is_some());
        assert!(!state.is_syncing());
    }

    #[test]
    fn test_sync_status_clone() {
        let status = SyncStatus::Success {
            timestamp: Local::now(),
            imported: 10,
        };
        let cloned = status.clone();
        if let SyncStatus::Success { imported, .. } = cloned {
            assert_eq!(imported, 10);
        } else {
            panic!("Expected Success status");
        }
    }

    #[test]
    fn test_format_relative_time_boundary_59_seconds() {
        let timestamp = Local::now() - chrono::Duration::seconds(59);
        assert_eq!(format_relative_time(timestamp), "just now");
    }

    #[test]
    fn test_format_relative_time_boundary_60_seconds() {
        let timestamp = Local::now() - chrono::Duration::seconds(60);
        assert_eq!(format_relative_time(timestamp), "1m ago");
    }

    #[test]
    fn test_format_relative_time_boundary_59_minutes() {
        let timestamp = Local::now() - chrono::Duration::minutes(59);
        assert_eq!(format_relative_time(timestamp), "59m ago");
    }

    #[test]
    fn test_format_relative_time_boundary_60_minutes() {
        let timestamp = Local::now() - chrono::Duration::minutes(60);
        assert_eq!(format_relative_time(timestamp), "1h ago");
    }

    #[test]
    fn test_format_relative_time_boundary_23_hours() {
        let timestamp = Local::now() - chrono::Duration::hours(23);
        assert_eq!(format_relative_time(timestamp), "23h ago");
    }

    #[test]
    fn test_format_relative_time_boundary_24_hours() {
        let timestamp = Local::now() - chrono::Duration::hours(24);
        assert_eq!(format_relative_time(timestamp), "1d ago");
    }

    #[test]
    fn test_format_relative_time_multiple_days() {
        let timestamp = Local::now() - chrono::Duration::days(7);
        assert_eq!(format_relative_time(timestamp), "7d ago");
    }
}
