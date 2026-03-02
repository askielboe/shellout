# Shellout - Project Overview

## Purpose
Personal finance transaction viewer and categorizer TUI application. Allows users to:
- Import bank transactions from JSON
- View and navigate transactions
- Categorize transactions with fuzzy search
- Track spending by category in a budget view
- Reconcile transactions against bank statements
- Sync changes to iOS companion app via iCloud Drive (SQLite Session Extension changesets)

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
- macOS (Darwin) - Rust TUI app
- iOS - SwiftUI companion app (in `ios/` directory)
- Database stored at: `~/Library/Application Support/shellout/transactions.db`

## iOS App (ShelloutBudget)
- **Location**: `ios/` directory
- **Language**: Swift 5.10, SwiftUI
- **Platform**: iOS 17+ / macOS 14+
- **Purpose**: Budget viewer and editor companion app with bidirectional iCloud sync
- **Files**:
  - `ContentView.swift` — Root view with database file picker
  - `BudgetListView.swift` — Budget categories list with month navigation, budget editing (swipe-to-edit)
  - `CoreBridge.swift` — Bridge between local Swift types and Rust FFI (read + write operations)
  - `SyncService.swift` — iCloud Drive sync: polling, changeset apply, device identity
  - `BudgetCalculator.swift` — Legacy Swift calculations (used by SPM tests)
  - `DatabaseReader.swift` — SQLite database reader
  - `Models.swift` — Data models (Transaction, CategorySum, etc.)
- **Key**: Uses security-scoped bookmarks for database access; reads and writes the same SQLite database as the TUI app via shellout-core FFI
