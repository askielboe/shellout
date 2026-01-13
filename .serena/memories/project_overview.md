# Shellout - Project Overview

## Purpose
Personal finance transaction viewer and categorizer TUI application. Allows users to:
- Import bank transactions from JSON
- View and navigate transactions
- Categorize transactions with fuzzy search
- Track spending by category in a budget view
- Reconcile transactions against bank statements

## Tech Stack
- **Language**: Rust (2024 edition)
- **TUI Framework**: ratatui 0.29 with crossterm 0.28
- **Database**: SQLite via rusqlite 0.32
- **Error Handling**: color-eyre 0.6
- **Serialization**: serde + serde_json
- **Date Handling**: chrono 0.4
- **Money**: rust_decimal (never use f64 for money)
- **Paths**: directories crate for platform-specific paths

## Platform
- macOS (Darwin)
- Database stored at: `~/Library/Application Support/shellout/transactions.db`
