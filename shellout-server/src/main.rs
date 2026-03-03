use axum::extract::DefaultBodyLimit;
use clap::{Parser, Subcommand};
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use shellout_server::config::{Config, generate_api_key};
use shellout_server::state::AppState;

#[derive(Parser)]
#[command(name = "shellout-server", about = "Shellout REST API server")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the HTTP server (default).
    Serve,
    /// Create a new database and print a generated API key.
    Init {
        /// Path to the database file.
        #[arg(long)]
        db_path: String,
    },
    /// Copy an existing database as the server database.
    Seed {
        /// Path to the source database.
        #[arg(long)]
        source: String,
        /// Path to the destination database.
        #[arg(long)]
        db_path: String,
    },
    /// Show or regenerate the API key.
    Token {
        #[command(subcommand)]
        action: TokenAction,
    },
}

#[derive(Subcommand)]
enum TokenAction {
    /// Generate a new API key.
    Generate,
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    match cli.command.unwrap_or(Commands::Serve) {
        Commands::Serve => serve().await,
        Commands::Init { db_path } => init_db(&db_path),
        Commands::Seed { source, db_path } => seed_db(&source, &db_path),
        Commands::Token { action } => match action {
            TokenAction::Generate => {
                let key = generate_api_key();
                println!("{}", key);
            }
        },
    }
}

fn init_db(db_path: &str) {
    let conn = shellout_core::db::open_readwrite(db_path).expect("Failed to open/create database");
    shellout_core::db::init_db(&conn).expect("Failed to initialize database schema");
    let key = generate_api_key();
    println!("Database created at: {}", db_path);
    println!("Generated API key: {}", key);
    println!();
    println!("Start the server with:");
    println!(
        "  SHELLOUT_DB_PATH={} SHELLOUT_API_KEY={} shellout-server serve",
        db_path, key
    );
}

fn seed_db(source: &str, db_path: &str) {
    std::fs::copy(source, db_path).expect("Failed to copy database");
    // Run init_db to add any missing tables (e.g., changeset_log)
    let conn = shellout_core::db::open_readwrite(db_path).expect("Failed to open database");
    shellout_core::db::init_db(&conn).expect("Failed to initialize database schema");
    // Clear any client sync identity inherited from the source database
    // so clients don't share the same device_id.
    conn.execute_batch("DELETE FROM sync_state WHERE key IN ('device_id', 'next_seq')")
        .expect("Failed to clear sync identity");
    println!("Database seeded from '{}' to '{}'", source, db_path);
}

async fn serve() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let config = Config::from_env().expect("Invalid configuration");

    let spiir_creds = match (config.spiir_username, config.spiir_password) {
        (Some(u), Some(p)) if !u.is_empty() && !p.is_empty() => Some((u, p)),
        _ => None,
    };
    let state = AppState::with_spiir(&config.db_path, &config.api_key, spiir_creds)
        .expect("Failed to initialize application state");

    let app = shellout_server::routes::api_router(state)
        .layer(DefaultBodyLimit::max(10 * 1024 * 1024)) // 10 MB
        .layer(TraceLayer::new_for_http())
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods([
                    axum::http::Method::GET,
                    axum::http::Method::POST,
                    axum::http::Method::PUT,
                    axum::http::Method::DELETE,
                ])
                .allow_headers([
                    axum::http::header::AUTHORIZATION,
                    axum::http::header::CONTENT_TYPE,
                ]),
        );

    let listener = tokio::net::TcpListener::bind(&config.bind_addr)
        .await
        .unwrap_or_else(|e| panic!("Failed to bind to {}: {}", config.bind_addr, e));

    tracing::info!("shellout-server listening on {}", config.bind_addr);
    axum::serve(listener, app).await.unwrap();
}
