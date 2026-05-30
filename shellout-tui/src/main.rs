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
mod spiir;
mod state;
mod status;
mod suggestion;
mod sync;
mod test_utils;
mod tui;
mod utils;
mod write_queue;

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;

use color_eyre::Result;

use app::{App, AppConfig};
use config::LocalConfig;
use repository::{
    AccountRepository, BudgetRepository, CategoryRepository, HttpRepository, ScheduleRepository,
    SettingsRepository, TransactionRepository,
};
use write_queue::BackgroundWriter;

fn print_usage() {
    eprintln!("Usage: shellout <command>");
    eprintln!();
    eprintln!("Commands:");
    eprintln!("  import <file>       Import transactions from JSON file");
    eprintln!("  spiir-fetch [file]  Fetch transactions from Spiir, write to file or stdout");
    eprintln!("  view                View transactions in TUI (default)");
}

/// Reads a line from stdin, trimming whitespace.
fn read_line() -> Result<String> {
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    Ok(input.trim().to_string())
}

/// Interactively prompts the user for server URL and API key when no server
/// is configured. Validates the connection before saving.
fn prompt_server_config(mut config: LocalConfig) -> Result<(String, String, LocalConfig)> {
    const DEFAULT_URL: &str = "http://localhost:3000";

    println!("No server configured. Let's set it up.\n");

    loop {
        print!("Server URL [{DEFAULT_URL}]: ");
        io::stdout().flush()?;
        let url_input = read_line()?;
        let server_url = if url_input.is_empty() {
            DEFAULT_URL.to_string()
        } else {
            url_input
        };

        print!("API Key: ");
        io::stdout().flush()?;
        let api_key = read_line()?;
        if api_key.is_empty() {
            println!("API key cannot be empty.\n");
            continue;
        }

        print!("Connecting... ");
        io::stdout().flush()?;

        let temp_config = LocalConfig::default();
        let repo = HttpRepository::new(server_url.clone(), api_key.clone(), temp_config);
        match repo.health_check() {
            Ok(()) => {
                println!("✓ Connected!");
                config.server_url = Some(server_url.clone());
                config.server_api_key = Some(api_key.clone());
                config.save()?;
                println!(
                    "Configuration saved to {}\n",
                    LocalConfig::path()?.display()
                );
                return Ok((server_url, api_key, config));
            }
            Err(e) => {
                println!("✗ Failed");
                println!("Could not connect: {e}\n");
                print!("Try again? [Y/n]: ");
                io::stdout().flush()?;
                let answer = read_line()?;
                if answer.eq_ignore_ascii_case("n") {
                    std::process::exit(1);
                }
                println!();
            }
        }
    }
}

/// Ensures a server URL + API key are configured, prompting the user if not.
///
/// Pulled out of `main` so commands that do not need a server (e.g.
/// `spiir-fetch`) can skip the prompt entirely.
fn ensure_server_config(config: LocalConfig) -> Result<(String, String, LocalConfig)> {
    match config.server_config() {
        Some((url, key)) => Ok((url.to_string(), key.to_string(), config)),
        None => prompt_server_config(config),
    }
}

fn main() -> Result<()> {
    color_eyre::install()?;

    let args: Vec<String> = std::env::args().collect();
    let command = args.get(1).map(|s| s.as_str());

    // Load local config
    let config = LocalConfig::load()?;

    if let Some("spiir-fetch") = command {
        // Local-only command — no server connection needed.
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

    let (server_url, api_key, config) = ensure_server_config(config)?;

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
            let repo = HttpRepository::new(server_url.clone(), api_key.clone(), config);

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
            let matched_ids = repo.load_matched_transaction_ids().unwrap_or_default();
            let ignored_suggestions = repo.load_ignored_suggestions().unwrap_or_default();

            // Create background writer for non-blocking HTTP writes
            let writer = BackgroundWriter::new(server_url, api_key);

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
                writer: Some(writer),
                matched_ids,
                ignored_suggestions,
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
