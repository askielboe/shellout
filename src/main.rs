mod action;
mod app;
mod budget;
mod db;
mod input;
mod models;
mod picker;
mod schedule;

use std::path::PathBuf;

use color_eyre::Result;
use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::execute;
use rusqlite::Connection;

use app::App;
use db::{get_db_path, import_transactions, init_db, load_account_order, load_accounts, load_archived_accounts, load_category_order, load_hidden_categories, load_scheduled_transactions, load_transactions};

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
            let file = args.get(2).ok_or_else(|| {
                color_eyre::eyre::eyre!("Usage: shellout import <file>")
            })?;
            let path = PathBuf::from(file);
            let (imported, skipped) = import_transactions(&conn, &path)?;
            println!("Imported {} transactions ({} duplicates skipped)", imported, skipped);
            println!("Database: {}", db_path.display());
        }
        Some("view") | None => {
            let transactions = load_transactions(&conn)?;
            let accounts = load_accounts(&conn)?;
            let archived = load_archived_accounts(&conn)?;
            let account_order = load_account_order(&conn)?;
            let category_order = load_category_order(&conn)?;
            let hidden_categories = load_hidden_categories(&conn)?;
            let schedules = load_scheduled_transactions(&conn)?;
            drop(conn);
            if transactions.is_empty() {
                eprintln!("No transactions found. Import some first:");
                eprintln!("  shellout import <file.json>");
                return Ok(());
            }
            let app = App::new(transactions, accounts, archived, account_order, category_order, hidden_categories, schedules, db_path);

            let panic_hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                let _ = execute!(std::io::stdout(), DisableMouseCapture);
                let _ = ratatui::restore();
                panic_hook(info);
            }));

            let terminal = ratatui::init();
            let result = (|| {
                execute!(std::io::stdout(), EnableMouseCapture)?;
                app.run(terminal)
            })();
            let _ = execute!(std::io::stdout(), DisableMouseCapture);
            ratatui::restore();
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
