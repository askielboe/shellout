use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use chrono::{DateTime, Local};
use reqwest::blocking::Client;
use scraper::{Html, Selector};

const SPIIR_BASE_URL: &str = "https://mine.spiir.dk";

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

#[derive(Debug)]
pub enum SyncEvent {
    Started,
    Progress(String),
    Completed { json_path: PathBuf },
    Error(String),
}

#[derive(Debug, Clone)]
pub struct SyncConfig {
    pub username: String,
    pub password: String,
}

/// Tracks the state of a background sync operation.
pub struct SyncState {
    pub status: SyncStatus,
    pub last_sync: Option<DateTime<Local>>,
    receiver: Option<Receiver<SyncEvent>>,
}

impl Default for SyncState {
    fn default() -> Self {
        Self {
            status: SyncStatus::Idle,
            last_sync: None,
            receiver: None,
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
        Self {
            status,
            last_sync,
            receiver: None,
        }
    }

    pub fn is_syncing(&self) -> bool {
        matches!(self.status, SyncStatus::Syncing { .. })
    }

    pub fn start_sync(&mut self, config: &SyncConfig, output_path: PathBuf) -> bool {
        if self.is_syncing() {
            return false;
        }

        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        self.status = SyncStatus::Syncing {
            started: Instant::now(),
        };

        let config = config.clone();
        thread::spawn(move || {
            run_sync_process(config, output_path, sender);
        });

        true
    }

    pub fn poll_events(&mut self) -> Vec<SyncEvent> {
        let mut events = Vec::new();
        if let Some(ref receiver) = self.receiver {
            while let Ok(event) = receiver.try_recv() {
                events.push(event);
            }
        }
        events
    }

    pub fn handle_event(&mut self, event: SyncEvent) -> Option<PathBuf> {
        match event {
            SyncEvent::Started => {
                self.status = SyncStatus::Syncing {
                    started: Instant::now(),
                };
                None
            }
            SyncEvent::Progress(_msg) => None,
            SyncEvent::Completed { json_path } => {
                let now = Local::now();
                self.status = SyncStatus::Success {
                    timestamp: now,
                    imported: 0,
                };
                self.last_sync = Some(now);
                self.receiver = None;
                Some(json_path)
            }
            SyncEvent::Error(message) => {
                self.status = SyncStatus::Error { message };
                self.receiver = None;
                None
            }
        }
    }

    pub fn update_import_stats(&mut self, imported: usize) {
        if let SyncStatus::Success { timestamp, .. } = self.status {
            self.status = SyncStatus::Success {
                timestamp,
                imported,
            };
        }
    }
}

fn run_sync_process(config: SyncConfig, output_path: PathBuf, sender: Sender<SyncEvent>) {
    let _ = sender.send(SyncEvent::Started);

    match sync_spiir(&config, &output_path, &sender) {
        Ok(()) => {
            let _ = sender.send(SyncEvent::Completed {
                json_path: output_path,
            });
        }
        Err(e) => {
            let _ = sender.send(SyncEvent::Error(e));
        }
    }
}

fn sync_spiir(
    config: &SyncConfig,
    output_path: &PathBuf,
    sender: &Sender<SyncEvent>,
) -> Result<(), String> {
    let _ = sender.send(SyncEvent::Progress("Connecting to Spiir...".to_string()));

    let client = Client::builder()
        .cookie_store(true)
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36")
        .redirect(reqwest::redirect::Policy::limited(10))
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {}", e))?;

    let _ = sender.send(SyncEvent::Progress("Fetching login page...".to_string()));
    let login_page = client
        .get(format!("{}/log-ind", SPIIR_BASE_URL))
        .send()
        .map_err(|e| format!("Failed to fetch login page: {}", e))?;

    if !login_page.status().is_success() {
        return Err(format!(
            "Login page returned status: {}",
            login_page.status()
        ));
    }

    let html = login_page
        .text()
        .map_err(|e| format!("Failed to read login page: {}", e))?;

    let csrf_token = extract_csrf_token(&html)?;

    let _ = sender.send(SyncEvent::Progress("Logging in...".to_string()));
    let login_resp = client
        .post(format!("{}/log-ind", SPIIR_BASE_URL))
        .form(&[
            ("Email", config.username.as_str()),
            ("Password", config.password.as_str()),
            ("RememberEmail", "false"),
            ("__RequestVerificationToken", &csrf_token),
        ])
        .send()
        .map_err(|e| format!("Login request failed: {}", e))?;

    let final_url = login_resp.url().to_string();
    let body = login_resp
        .text()
        .map_err(|e| format!("Failed to read login response: {}", e))?;

    if body.contains("Forkert") || body.contains("ugyldig") {
        return Err("Login failed: invalid credentials".to_string());
    }

    if !final_url.contains("overblik") && !body.contains("Log ud") && !body.contains("Overblik") {
        return Err("Login failed: unexpected response".to_string());
    }

    let _ = sender.send(SyncEvent::Progress(
        "Downloading transactions...".to_string(),
    ));
    let export_resp = client
        .get(format!(
            "{}/Profile/ExportAllPostingsToJson",
            SPIIR_BASE_URL
        ))
        .send()
        .map_err(|e| format!("Export request failed: {}", e))?;

    if !export_resp.status().is_success() {
        return Err(format!("Export returned status: {}", export_resp.status()));
    }

    let json_data = export_resp
        .text()
        .map_err(|e| format!("Failed to read export data: {}", e))?;

    if !json_data.starts_with('[') {
        return Err("Export did not return valid JSON".to_string());
    }

    let _ = sender.send(SyncEvent::Progress(format!(
        "Saving {} bytes...",
        json_data.len()
    )));

    fs::write(output_path, &json_data).map_err(|e| format!("Failed to save export: {}", e))?;

    Ok(())
}

fn extract_csrf_token(html: &str) -> Result<String, String> {
    let document = Html::parse_document(html);
    let selector = Selector::parse("input[name='__RequestVerificationToken']")
        .map_err(|_| "Invalid selector")?;

    document
        .select(&selector)
        .next()
        .and_then(|el| el.value().attr("value"))
        .map(|s| s.to_string())
        .ok_or_else(|| "CSRF token not found".to_string())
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

pub fn get_sync_data_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "shellout").map(|dirs| dirs.data_dir().to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_csrf_token_valid() {
        let html = r#"
            <html>
            <form>
                <input name="Email" type="text" />
                <input name="__RequestVerificationToken" type="hidden" value="abc123token" />
            </form>
            </html>
        "#;
        let result = extract_csrf_token(html);
        assert_eq!(result, Ok("abc123token".to_string()));
    }

    #[test]
    fn test_extract_csrf_token_missing() {
        let html = r#"
            <html>
            <form>
                <input name="Email" type="text" />
            </form>
            </html>
        "#;
        let result = extract_csrf_token(html);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), "CSRF token not found");
    }

    #[test]
    fn test_extract_csrf_token_empty_value() {
        let html = r#"
            <input name="__RequestVerificationToken" type="hidden" value="" />
        "#;
        let result = extract_csrf_token(html);
        assert_eq!(result, Ok("".to_string()));
    }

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
    fn test_sync_state_handle_started_event() {
        let mut state = SyncState::with_last_sync(None);
        let result = state.handle_event(SyncEvent::Started);
        assert!(result.is_none());
        assert!(state.is_syncing());
    }

    #[test]
    fn test_sync_state_handle_completed_event() {
        let mut state = SyncState::with_last_sync(None);
        state.status = SyncStatus::Syncing {
            started: Instant::now(),
        };

        let path = PathBuf::from("/tmp/test.json");
        let result = state.handle_event(SyncEvent::Completed {
            json_path: path.clone(),
        });

        assert_eq!(result, Some(path));
        assert!(matches!(state.status, SyncStatus::Success { .. }));
        assert!(state.last_sync.is_some());
        assert!(!state.is_syncing());
    }

    #[test]
    fn test_sync_state_handle_error_event() {
        let mut state = SyncState::with_last_sync(None);
        state.status = SyncStatus::Syncing {
            started: Instant::now(),
        };

        let result = state.handle_event(SyncEvent::Error("Network error".to_string()));

        assert!(result.is_none());
        assert!(matches!(state.status, SyncStatus::Error { .. }));
        assert!(!state.is_syncing());
    }

    #[test]
    fn test_sync_state_update_import_stats() {
        let mut state = SyncState::with_last_sync(None);
        state.status = SyncStatus::Success {
            timestamp: Local::now(),
            imported: 0,
        };

        state.update_import_stats(100);

        if let SyncStatus::Success { imported, .. } = state.status {
            assert_eq!(imported, 100);
        } else {
            panic!("Expected Success status");
        }
    }

    #[test]
    fn test_sync_state_update_import_stats_noop_when_not_success() {
        let mut state = SyncState::with_last_sync(None);
        state.update_import_stats(100);
        assert!(matches!(state.status, SyncStatus::Idle));
    }

    #[test]
    fn test_sync_config_clone() {
        let config = SyncConfig {
            username: "test@example.com".to_string(),
            password: "secret".to_string(),
        };
        let cloned = config.clone();
        assert_eq!(cloned.username, "test@example.com");
        assert_eq!(cloned.password, "secret");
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
    fn test_sync_state_handle_progress_event() {
        let mut state = SyncState::with_last_sync(None);
        state.status = SyncStatus::Syncing {
            started: Instant::now(),
        };
        let result = state.handle_event(SyncEvent::Progress("Downloading...".to_string()));
        assert!(result.is_none());
        // Status should remain syncing
        assert!(state.is_syncing());
    }

    #[test]
    fn test_sync_state_poll_events_empty_when_no_receiver() {
        let mut state = SyncState::default();
        let events = state.poll_events();
        assert!(events.is_empty());
    }

    #[test]
    fn test_sync_status_syncing_has_started_time() {
        let started = Instant::now();
        let status = SyncStatus::Syncing { started };
        if let SyncStatus::Syncing { started: s } = status {
            assert!(s.elapsed().as_secs() < 1);
        } else {
            panic!("Expected Syncing status");
        }
    }

    #[test]
    fn test_sync_status_success_has_timestamp_and_imported() {
        let timestamp = Local::now();
        let status = SyncStatus::Success {
            timestamp,
            imported: 42,
        };
        if let SyncStatus::Success { imported, .. } = status {
            assert_eq!(imported, 42);
        } else {
            panic!("Expected Success status");
        }
    }

    #[test]
    fn test_sync_status_error_has_message() {
        let status = SyncStatus::Error {
            message: "Connection failed".to_string(),
        };
        if let SyncStatus::Error { message } = status {
            assert_eq!(message, "Connection failed");
        } else {
            panic!("Expected Error status");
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

    #[test]
    fn test_extract_csrf_token_multiple_inputs() {
        let html = r#"
            <html>
            <form>
                <input name="other_token" type="hidden" value="wrong" />
                <input name="__RequestVerificationToken" type="hidden" value="correct_token" />
                <input name="another" type="text" value="text" />
            </form>
            </html>
        "#;
        let result = extract_csrf_token(html);
        assert_eq!(result, Ok("correct_token".to_string()));
    }

    #[test]
    fn test_extract_csrf_token_no_form() {
        let html = r#"<html><body>No form here</body></html>"#;
        let result = extract_csrf_token(html);
        assert!(result.is_err());
    }

    #[test]
    fn test_sync_event_debug_format() {
        let event = SyncEvent::Progress("Test".to_string());
        let debug_str = format!("{:?}", event);
        assert!(debug_str.contains("Progress"));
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
    fn test_sync_state_receiver_cleared_on_completion() {
        let mut state = SyncState::with_last_sync(None);
        state.status = SyncStatus::Syncing {
            started: Instant::now(),
        };
        // Simulate having a receiver
        let (_, receiver) = std::sync::mpsc::channel();
        state.receiver = Some(receiver);

        state.handle_event(SyncEvent::Completed {
            json_path: PathBuf::from("/tmp/test.json"),
        });

        assert!(state.receiver.is_none());
    }

    #[test]
    fn test_sync_state_receiver_cleared_on_error() {
        let mut state = SyncState::with_last_sync(None);
        state.status = SyncStatus::Syncing {
            started: Instant::now(),
        };
        let (_, receiver) = std::sync::mpsc::channel();
        state.receiver = Some(receiver);

        state.handle_event(SyncEvent::Error("Failed".to_string()));

        assert!(state.receiver.is_none());
    }
}
