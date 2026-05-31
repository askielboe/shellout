pub mod accounts;
pub mod budgets;
pub mod schedules;
pub mod settings;
pub mod transactions;

pub use accounts::*;
pub use budgets::*;
pub use schedules::*;
pub use settings::*;
pub use transactions::*;

use color_eyre::Result;
use rusqlite::Connection;

/// Test-only convenience wrapper around [`shellout_core::db::init_db`] that
/// surfaces errors as `color_eyre::Report`. Test fixtures use this to keep
/// `.unwrap()` chains uniform; prod calls [`shellout_core::db::init_db`]
/// directly at startup (see `main.rs`).
#[cfg(test)]
pub fn init_db(conn: &Connection) -> Result<()> {
    shellout_core::db::init_db(conn).map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

/// Renames a category across all tables in the database.
/// This is a cross-domain operation that touches 8 tables.
pub fn rename_category(conn: &Connection, old_name: &str, new_name: &str) -> Result<Vec<String>> {
    shellout_core::db::rename_category(conn, old_name, new_name)
        .map_err(|e| color_eyre::eyre::eyre!("{e}"))
}

#[cfg(test)]
mod tests;
