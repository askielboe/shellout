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
mod state;
mod status;
mod suggestion;
mod synci;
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
    eprintln!("  synci-fetch [file]  Fetch transactions from Synci, write to file or stdout");
    eprintln!("  view                View transactions in TUI (default)");
}

fn main() -> Result<()> {
    color_eyre::install()?;

    let args: Vec<String> = std::env::args().collect();
    let command = args.get(1).map(|s| s.as_str());

    let config = LocalConfig::load()?;

    if let Some("synci-fetch") = command {
        let cfg_path = LocalConfig::path()?;
        let token = config.synci_token.as_deref().ok_or_else(|| {
            color_eyre::eyre::eyre!(
                "Synci token not configured (set synci_token in {})",
                cfg_path.display()
            )
        })?;
        let data = synci::fetch(
            token,
            config.synci_import_after.as_deref(),
            &config.synci_exclude_accounts,
        )
        .map_err(|e| color_eyre::eyre::eyre!("Synci fetch failed: {}", e))?;
        for acc in &data.accounts {
            eprintln!("  account {}: {} {}", acc.name, acc.balance, acc.currency);
        }
        if let Some(path) = args.get(2) {
            fs::write(path, &data.transactions_json)?;
            eprintln!("Wrote Synci export to {path}");
        } else {
            print!("{}", data.transactions_json);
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
                eprintln!("  shellout synci-fetch | shellout import /dev/stdin");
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
            let synci_token = repo.load_synci_token()?;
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
                settings.set_synci_token(synci_token);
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
