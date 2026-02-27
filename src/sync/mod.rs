mod spiir;

pub mod manager;
pub mod protocol;

pub use spiir::{SyncConfig, SyncState, SyncStatus, format_relative_time, get_sync_data_dir};
