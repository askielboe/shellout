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
mod tests;
