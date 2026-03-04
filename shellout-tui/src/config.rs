use std::fs;
use std::path::PathBuf;

use chrono::{DateTime, Local};
use color_eyre::Result;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

/// Local configuration stored in `~/.config/shellout/config.toml`.
///
/// Contains TUI-only settings (panel sizes, Spiir credentials) and
/// server connection info. Synced settings (budget_start_date, etc.)
/// are stored on the server.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalConfig {
    pub server_url: Option<String>,
    pub server_api_key: Option<String>,
    pub left_panel_width: Option<u16>,
    pub right_panel_width: Option<u16>,
    pub spiir_username: Option<String>,
    pub spiir_password: Option<String>,
    pub last_sync: Option<String>,
}

impl LocalConfig {
    /// Returns the config file path: `~/.config/shellout/config.toml` (macOS).
    pub fn path() -> Result<PathBuf> {
        let proj_dirs = ProjectDirs::from("", "", "shellout")
            .ok_or_else(|| color_eyre::eyre::eyre!("Could not determine config directory"))?;
        Ok(proj_dirs.config_dir().join("config.toml"))
    }

    /// Loads the config from disk, returning defaults if the file doesn't exist.
    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        if !path.exists() {
            return Ok(Self::default());
        }
        let contents = fs::read_to_string(&path)?;
        let config: Self = toml::from_str(&contents)?;
        Ok(config)
    }

    /// Saves the config to disk, creating parent directories as needed.
    pub fn save(&self) -> Result<()> {
        let path = Self::path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let contents = toml::to_string_pretty(self)?;
        fs::write(&path, contents)?;
        Ok(())
    }

    /// Returns server connection config if both URL and API key are set.
    pub fn server_config(&self) -> Option<(&str, &str)> {
        match (&self.server_url, &self.server_api_key) {
            (Some(url), Some(key)) if !url.is_empty() && !key.is_empty() => {
                Some((url.as_str(), key.as_str()))
            }
            _ => None,
        }
    }

    /// Returns panel sizes with defaults.
    pub fn panel_sizes(&self) -> (u16, u16) {
        (
            self.left_panel_width.unwrap_or(30),
            self.right_panel_width.unwrap_or(40),
        )
    }

    /// Returns the last sync timestamp, if set and parseable.
    pub fn last_sync_time(&self) -> Option<DateTime<Local>> {
        self.last_sync
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&Local))
    }

    /// Stores a sync timestamp.
    pub fn set_last_sync(&mut self, ts: DateTime<Local>) {
        self.last_sync = Some(ts.to_rfc3339());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = LocalConfig::default();
        assert!(config.server_url.is_none());
        assert!(config.server_api_key.is_none());
        assert_eq!(config.panel_sizes(), (30, 40));
        assert!(config.server_config().is_none());
        assert!(config.last_sync_time().is_none());
    }

    #[test]
    fn test_server_config() {
        let config = LocalConfig {
            server_url: Some("http://localhost:3000".into()),
            server_api_key: Some("secret".into()),
            ..Default::default()
        };
        let (url, key) = config.server_config().unwrap();
        assert_eq!(url, "http://localhost:3000");
        assert_eq!(key, "secret");
    }

    #[test]
    fn test_server_config_empty_values() {
        let config = LocalConfig {
            server_url: Some(String::new()),
            server_api_key: Some("secret".into()),
            ..Default::default()
        };
        assert!(config.server_config().is_none());
    }

    #[test]
    fn test_roundtrip_toml() {
        let config = LocalConfig {
            server_url: Some("http://localhost:3000".into()),
            server_api_key: Some("abc123".into()),
            left_panel_width: Some(25),
            right_panel_width: Some(45),
            spiir_username: Some("user@example.com".into()),
            spiir_password: Some("pass".into()),
            last_sync: Some("2025-12-01T10:00:00+01:00".into()),
        };
        let toml_str = toml::to_string_pretty(&config).unwrap();
        let parsed: LocalConfig = toml::from_str(&toml_str).unwrap();
        assert_eq!(parsed.server_url, config.server_url);
        assert_eq!(parsed.server_api_key, config.server_api_key);
        assert_eq!(parsed.left_panel_width, config.left_panel_width);
        assert_eq!(parsed.right_panel_width, config.right_panel_width);
    }

    #[test]
    fn test_last_sync_time() {
        let config = LocalConfig {
            last_sync: Some("2025-12-01T10:00:00+01:00".into()),
            ..Default::default()
        };
        assert!(config.last_sync_time().is_some());

        let config = LocalConfig {
            last_sync: Some("invalid".into()),
            ..Default::default()
        };
        assert!(config.last_sync_time().is_none());
    }
}
