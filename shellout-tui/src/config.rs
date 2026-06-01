use std::fs;
use std::path::PathBuf;

use chrono::{DateTime, Local};
use color_eyre::Result;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

/// Local configuration stored in `~/.config/shellout/config.toml`.
///
/// Local-first: holds panel sizes, the optional Synci API token (a literal
/// token or an `op://` 1Password reference), the resolved path to the SQLite
/// database, and a timestamp of the last successful Synci import (for status
/// display).
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalConfig {
    /// Path to the SQLite database file. When `None`, falls back to the
    /// platform's data directory (see [`Self::db_path`]).
    pub db_path: Option<String>,
    pub left_panel_width: Option<u16>,
    pub right_panel_width: Option<u16>,
    /// Synci Personal Access Token, or an `op://` 1Password reference resolved
    /// at sync time via the `op` CLI.
    pub synci_token: Option<String>,
    /// Cutover date (`YYYY-MM-DD`) for Synci imports: transactions dated on or
    /// before it are skipped (already imported from the previous source). Set
    /// automatically to the newest existing transaction on the first Synci sync
    /// over pre-existing data, so the historical overlap isn't re-imported as
    /// duplicates under Synci's different transaction IDs.
    pub synci_import_after: Option<String>,
    /// Synci account names (as Synci labels them) to exclude from import
    /// entirely — the account and its transactions are skipped.
    pub synci_exclude_accounts: Vec<String>,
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

    /// Returns the configured database path, falling back to the platform's
    /// data directory under `shellout/transactions.db`.
    pub fn db_path(&self) -> Result<PathBuf> {
        if let Some(p) = &self.db_path
            && !p.is_empty()
        {
            return Ok(PathBuf::from(p));
        }
        let proj_dirs = ProjectDirs::from("", "", "shellout")
            .ok_or_else(|| color_eyre::eyre::eyre!("Could not determine data directory"))?;
        Ok(proj_dirs.data_dir().join("transactions.db"))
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
