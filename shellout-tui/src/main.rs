mod action;
mod app;
mod components;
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

use std::path::PathBuf;
use std::sync::Arc;

use color_eyre::Result;
use rusqlite::Connection;

use app::{App, AppConfig};
use db::{get_db_path, import_transactions, init_db};
use repository::{
    AccountRepository, BudgetRepository, CategoryRepository, ScheduleRepository,
    SettingsRepository, SqliteRepository, TransactionRepository,
};
use sync::manager::SyncManager;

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

    let db_path = get_db_path()?;
    let conn = Connection::open(&db_path)?;
    init_db(&conn)?;

    match command {
        Some("import") => {
            let file = args
                .get(2)
                .ok_or_else(|| color_eyre::eyre::eyre!("Usage: shellout import <file>"))?;
            let path = PathBuf::from(file);
            let (imported, skipped) = import_transactions(&conn, &path)?;
            println!(
                "Imported {} transactions ({} duplicates skipped)",
                imported, skipped
            );
            println!("Database: {}", db_path.display());
        }
        Some("view") | None => {
            drop(conn);

            let tmp_repo = SqliteRepository::new(db_path.clone());
            let server_config = tmp_repo.load_server_config()?;
            let server_url_setting = tmp_repo.load_server_setting("url")?;
            let server_api_key_setting = tmp_repo.load_server_setting("api_key")?;
            let last_sync = tmp_repo.load_last_sync()?;
            drop(tmp_repo);

            let sync_manager = if let Some((url, api_key)) = server_config {
                match SyncManager::new(db_path.clone(), url, api_key) {
                    Ok(sm) => {
                        let sm = Arc::new(sm);
                        if let Err(e) = sm.apply_incoming() {
                            eprintln!("Warning: failed to apply incoming sync: {}", e);
                        }
                        Some(sm)
                    }
                    Err(e) => {
                        eprintln!("Warning: sync disabled ({})", e);
                        None
                    }
                }
            } else {
                None
            };

            let repo = if let Some(ref sm) = sync_manager {
                SqliteRepository::with_sync(db_path, Arc::clone(sm))
            } else {
                SqliteRepository::new(db_path)
            };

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
                sync_manager,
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
