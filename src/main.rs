mod action;
mod app;
mod components;
mod db;
mod history;
mod input;
mod modals;
mod models;
mod navigation;
mod picker;
#[cfg(test)]
mod proptests;
mod recurring;
mod state;
mod suggestion;
mod sync;
mod test_utils;
mod tui;
mod utils;

use std::path::PathBuf;

use color_eyre::Result;
use rusqlite::Connection;

use app::{App, AppConfig};
use db::{
    get_db_path, import_transactions, init_db, load_account_order, load_accounts,
    load_archived_accounts, load_budget_start_date, load_category_order, load_folded_headers,
    load_hidden_categories, load_ignored_categories, load_inflow_categories, load_last_sync,
    load_panel_sizes, load_scheduled_transactions, load_sync_config, load_sync_setting,
    load_transactions,
};
use sync::SyncConfig;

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
    let mut conn = Connection::open(&db_path)?;
    init_db(&conn)?;

    match command {
        Some("import") => {
            let file = args
                .get(2)
                .ok_or_else(|| color_eyre::eyre::eyre!("Usage: shellout import <file>"))?;
            let path = PathBuf::from(file);
            let (imported, skipped) = import_transactions(&mut conn, &path)?;
            println!(
                "Imported {} transactions ({} duplicates skipped)",
                imported, skipped
            );
            println!("Database: {}", db_path.display());
        }
        Some("view") | None => {
            let transactions = load_transactions(&conn)?;
            let accounts = load_accounts(&conn)?;
            let archived = load_archived_accounts(&conn)?;
            let account_order = load_account_order(&conn)?;
            let category_order = load_category_order(&conn)?;
            let hidden_categories = load_hidden_categories(&conn)?;
            let ignored_categories = load_ignored_categories(&conn)?;
            let inflow_categories = load_inflow_categories(&conn)?;
            let folded_headers = load_folded_headers(&conn)?;
            let schedules = load_scheduled_transactions(&conn)?;
            let panel_sizes = load_panel_sizes(&conn)?;
            let budget_start_date = load_budget_start_date(&conn)?;
            let sync_user = load_sync_setting(&conn, "username")?;
            let sync_pass = load_sync_setting(&conn, "password")?;
            let sync_config = load_sync_config(&conn)?.map(|(user, pass)| SyncConfig {
                username: user,
                password: pass,
            });
            let last_sync = load_last_sync(&conn)?;
            drop(conn);

            if transactions.is_empty() {
                eprintln!("No transactions found. Import some first:");
                eprintln!("  shellout import <file.json>");
                return Ok(());
            }

            let mut app = App::new(AppConfig {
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
                db_path,
                panel_sizes,
                budget_start_date,
                last_sync,
            });
            app.sync_config = sync_config;
            if let Some(ref mut settings) = app.settings_view {
                settings.set_sync_config(sync_user, sync_pass);
            }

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
