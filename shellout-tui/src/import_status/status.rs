use std::time::Instant;

use chrono::{DateTime, Local};

#[derive(Debug, Clone)]
pub enum ImportStatus {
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
pub struct ImportState {
    pub status: ImportStatus,
    pub last_sync: Option<DateTime<Local>>,
}

impl Default for ImportState {
    fn default() -> Self {
        Self {
            status: ImportStatus::Idle,
            last_sync: None,
        }
    }
}

impl ImportState {
    pub fn with_last_sync(last_sync: Option<DateTime<Local>>) -> Self {
        let status = match last_sync {
            Some(timestamp) => ImportStatus::Success {
                timestamp,
                imported: 0,
            },
            None => ImportStatus::Idle,
        };
        Self { status, last_sync }
    }

    pub fn is_syncing(&self) -> bool {
        matches!(self.status, ImportStatus::Syncing { .. })
    }

    pub fn set_syncing(&mut self) {
        self.status = ImportStatus::Syncing {
            started: Instant::now(),
        };
    }

    pub fn set_success(&mut self, imported: usize) {
        let now = Local::now();
        self.status = ImportStatus::Success {
            timestamp: now,
            imported,
        };
        self.last_sync = Some(now);
    }

    pub fn set_error(&mut self, message: String) {
        self.status = ImportStatus::Error { message };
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
