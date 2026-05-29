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
mod tests;
