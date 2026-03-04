mod action;
mod app;
mod components;
mod config;
#[cfg(test)]
mod db;
mod filter;
mod history;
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
mod sync;
mod test_utils;
mod tui;
mod utils;

use std::fs;
use std::path::PathBuf;

use color_eyre::Result;

use app::{App, AppConfig};
use config::LocalConfig;
use repository::{
    AccountRepository, BudgetRepository, CategoryRepository, HttpRepository, ScheduleRepository,
    SettingsRepository, TransactionRepository,
};

fn print_usage() {
    eprintln!("Usage: shellout <command>");
    eprintln!();
    eprintln!("Commands:");
    eprintln!("  import <file>  Import transactions from JSON file");
    eprintln!("  view           View transactions in TUI (default)");
}

fn main() -> Result<()> {
    color_eyre::install()?;

    let args: Vec<String> = std::env::args().collect();
    let command = args.get(1).map(|s| s.as_str());

    // Load local config
    let config = LocalConfig::load()?;

    let (server_url, api_key) = match config.server_config() {
        Some((url, key)) => (url.to_string(), key.to_string()),
        None => {
            eprintln!("No server configured. Add server_url and server_api_key to:");
            eprintln!("  {}", LocalConfig::path()?.display());
            eprintln!();
            eprintln!("Example:");
            eprintln!("  server_url = \"http://localhost:3000\"");
            eprintln!("  server_api_key = \"your-api-key\"");
            std::process::exit(1);
        }
    };

    match command {
        Some("import") => {
            let file = args
                .get(2)
                .ok_or_else(|| color_eyre::eyre::eyre!("Usage: shellout import <file>"))?;
            let path = PathBuf::from(file);
            let json_body = fs::read_to_string(&path)?;
            let repo = HttpRepository::new(server_url, api_key, config);
            repo.health_check()?;
            let (imported, skipped) = repo.import_transactions_raw(&json_body)?;
            println!(
                "Imported {} transactions ({} duplicates skipped)",
                imported, skipped
            );
        }
        Some("view") | None => {
            let last_sync = config.last_sync_time();
            let server_url_setting = config.server_url.clone();
            let server_api_key_setting = config.server_api_key.clone();
            let repo = HttpRepository::new(server_url, api_key, config);

            // Health check
            if let Err(e) = repo.health_check() {
                eprintln!("Cannot connect to server: {}", e);
                std::process::exit(1);
            }

            // Load all initial data from server
            let transactions = repo.load_transactions()?;

            if transactions.is_empty() {
                eprintln!("No transactions found. Import some first:");
                eprintln!("  shellout import <file.json>");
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
            });
            if let Some(ref mut settings) = app.settings_view {
                settings.set_server_config(server_url_setting, server_api_key_setting);
            }

            // Initialize logging (keep guard alive until app exits)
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
