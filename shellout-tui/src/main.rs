mod action;
mod app;
mod components;
mod config;
mod db;
mod filter;
mod history;
mod import_status;
mod input;
mod logging;
mod modals;
mod models;
mod navigation;
mod notification;
mod picker;
#[cfg(test)]
mod proptests;
mod recurring;
mod repository;
mod spiir;
mod state;
mod status;
mod suggestion;
mod test_utils;
mod tui;
mod utils;
mod write_queue;

use std::fs;

use color_eyre::Result;

use app::{App, AppConfig};
use config::LocalConfig;
use repository::{
    AccountRepository, BudgetRepository, CategoryRepository, ScheduleRepository,
    SettingsRepository, SqliteRepository, TransactionRepository,
};

fn print_usage() {
    eprintln!("Usage: shellout <command>");
    eprintln!();
    eprintln!("Commands:");
    eprintln!("  import <file>       Import transactions from JSON file");
    eprintln!("  spiir-fetch [file]  Fetch transactions from Spiir, write to file or stdout");
    eprintln!("  view                View transactions in TUI (default)");
}

fn main() -> Result<()> {
    color_eyre::install()?;

    let args: Vec<String> = std::env::args().collect();
    let command = args.get(1).map(|s| s.as_str());

    let config = LocalConfig::load()?;

    if let Some("spiir-fetch") = command {
        let cfg_path = LocalConfig::path()?;
        let username = config.spiir_username.as_deref().ok_or_else(|| {
            color_eyre::eyre::eyre!(
                "Spiir username not configured (set spiir_username in {})",
                cfg_path.display()
            )
        })?;
        let password = config.spiir_password.as_deref().ok_or_else(|| {
            color_eyre::eyre::eyre!(
                "Spiir password not configured (set spiir_password in {})",
                cfg_path.display()
            )
        })?;
        let json = spiir::sync_spiir(username, password)
            .map_err(|e| color_eyre::eyre::eyre!("Spiir fetch failed: {}", e))?;
        if let Some(path) = args.get(2) {
            fs::write(path, &json)?;
            eprintln!("Wrote Spiir export to {path}");
        } else {
            print!("{json}");
        }
        return Ok(());
    }

    // Resolve the DB path (configured value or platform default) and ensure
    // the schema is initialised before any other command touches the DB.
    let db_path = config.db_path()?;
    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent)?;
    }
    {
        let conn = rusqlite::Connection::open(&db_path)?;
        shellout_core::db::init_db(&conn).map_err(|e| color_eyre::eyre::eyre!("{e}"))?;
    }

    match command {
        Some("import") => {
            let file = args
                .get(2)
                .ok_or_else(|| color_eyre::eyre::eyre!("Usage: shellout import <file>"))?;
            let json_body = fs::read_to_string(file)?;
            let conn = rusqlite::Connection::open(&db_path)?;
            let (imported, skipped) = shellout_core::db::import_transactions(&conn, &json_body)
                .map_err(|e| color_eyre::eyre::eyre!("{e}"))?;
            println!(
                "Imported {} transactions ({} duplicates skipped)",
                imported, skipped
            );
        }
        Some("view") | None => {
            let last_sync = config.last_sync_time();
            let repo = SqliteRepository::new(db_path, config);

            let transactions = repo.load_transactions()?;

            if transactions.is_empty() {
                eprintln!("No transactions found. Import some first:");
                eprintln!("  shellout import <file.json>");
                eprintln!("  shellout spiir-fetch | shellout import /dev/stdin");
                return Ok(());
            }

            let accounts = repo.load_accounts()?;
            let archived = repo.load_archived()?;
            let account_order = repo.load_order()?;
            let category_order = repo.load_category_order()?;
            let hidden_categories = repo.load_hidden_categories()?;
            let ignored_categories = repo.load_ignored_categories()?;
            let inflow_categories = repo.load_inflow_categories()?;
            let folded_headers = repo.load_folded_headers()?;
            let schedules = repo.load_schedules()?;
            let panel_sizes = repo.load_panel_sizes()?;
            let budget_start_date = repo.load_budget_start_date()?;
            let buffer_target = repo.load_buffer_target()?;
            let (spiir_username, spiir_password) = repo.load_spiir_credentials()?;
            let matched_ids = repo.load_matched_transaction_ids().unwrap_or_default();
            let ignored_suggestions = repo.load_ignored_suggestions().unwrap_or_default();

            let mut app = App::new(AppConfig {
                repo: Box::new(repo),
                transactions,
                accounts,
                archived,
                account_order,
                category_order,
                hidden_categories,
                ignored_categories,
                inflow_categories,
                folded_headers,
                schedules,
                panel_sizes,
                budget_start_date,
                buffer_target,
                last_sync,
                matched_ids,
                ignored_suggestions,
            });
            if let Some(ref mut settings) = app.settings_view {
                settings.set_spiir_credentials(spiir_username, spiir_password);
            }

            let _log_guard = logging::init();

            let terminal = tui::init()?;
            let result = app.run(terminal);
            tui::restore();
            result?;
        }
        Some(cmd) => {
            eprintln!("Unknown command: {}", cmd);
            print_usage();
            std::process::exit(1);
        }
    }

    Ok(())
}
