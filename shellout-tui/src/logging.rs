use std::path::PathBuf;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::prelude::*;

/// Returns the log directory path.
fn log_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "shellout").map(|dirs| dirs.data_dir().join("logs"))
}

/// Initializes logging with file output.
///
/// Returns a guard that must be kept alive for the duration of the program.
/// When the guard is dropped, the log file is flushed and closed.
pub fn init() -> Option<WorkerGuard> {
    let log_dir = log_dir()?;

    // Create log directory if it doesn't exist
    std::fs::create_dir_all(&log_dir).ok()?;

    // Set up daily rolling file appender
    let file_appender = tracing_appender::rolling::daily(&log_dir, "shellout.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    // Build subscriber with file output
    let subscriber = tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("shellout=info,warn")),
        )
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(non_blocking)
                .with_ansi(false)
                .with_span_events(FmtSpan::CLOSE)
                .with_target(true)
                .with_thread_ids(false)
                .with_file(true)
                .with_line_number(true),
        );

    tracing::subscriber::set_global_default(subscriber).ok()?;

    Some(guard)
}
