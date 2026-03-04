# Shellout - Project Overview

## Purpose
Personal finance transaction viewer and categorizer. Three-tier architecture:
- **shellout-server**: HTTP REST API server (Axum) for all data access, sync, and storage
- **shellout-tui**: Terminal UI (ratatui) — HTTP thin client that talks to shellout-server
- **shellout-core**: Shared Rust library with budget calculations, DB operations, fuzzy matching, category suggestion, recurring detection
- **iOS app**: Pure SwiftUI companion app — HTTP thin client (no Rust FFI)

## Tech Stack
- **Language**: Rust (2024 edition)
- **TUI Framework**: ratatui with crossterm
- **Server Framework**: Axum with Tower middleware
- **Database**: SQLite via rusqlite (server-side only)
- **Error Handling**: color-eyre
- **Serialization**: serde + serde_json
- **Date Handling**: chrono
- **Money**: rust_decimal (never use f64 for money)
- **Paths**: directories crate for platform-specific paths

## Platform
- macOS (Darwin) - Rust TUI app + server
- iOS - SwiftUI companion app (in `ios/` directory)
- Server database at: `~/Library/Application Support/shellout/transactions.db`

## iOS App (ShelloutBudget)
- **Location**: `ios/` directory
- **Language**: Swift 5.10, SwiftUI
- **Platform**: iOS 17+ / macOS 14+
- **Purpose**: Budget viewer and editor companion app
- **Data access**: All reads/writes via shellout-server HTTP REST API
- **No local database, no Rust FFI** — pure HTTP thin client
- **Build**: `xcodegen generate` in `ios/`, then open in Xcode
