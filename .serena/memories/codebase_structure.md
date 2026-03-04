# Codebase Structure

## shellout-core (shared library)
```
shellout-core/src/
├── lib.rs           # Entry point, calculate_budget_for_month()
├── models.rs        # Transaction, CategorySum, Recurrence, etc. (shared types)
├── calculations.rs  # Monthly totals, scheduled savings, category sums
├── rollover.rs      # Per-category rollover across months
├── month_utils.rs   # Month parsing, increment, decrement, months_between
├── stats.rs         # Category statistics (averages, monthly data)
├── db.rs            # SQLite operations, budget R/W with sync changeset capture
├── sync.rs          # Sync helpers: device ID, sequence tracking, changeset apply
├── matching.rs      # Fuzzy matching (fuzzy_score, payee_similarity) using nucleo-matcher
├── suggestion.rs    # Category suggestion scoring (payee, account, amount, recency)
└── recurring.rs     # Recurring transaction detection and pattern matching
```

## shellout-server (HTTP REST API)
```
shellout-server/src/
├── main.rs          # CLI entry point (serve, init, seed subcommands)
├── lib.rs           # Library entry point
├── config.rs        # Environment-based configuration
├── state.rs         # Shared application state (DB connection, config)
├── auth.rs          # Bearer token authentication middleware
├── error.rs         # API error types
├── spiir.rs         # Server-side Spiir bank sync
└── routes/          # Route handlers (health, sync, budget_view, transactions, etc.)
```

## TUI binary (HTTP thin client)
```
shellout-tui/src/
├── main.rs              # CLI entry point, loads config, creates HttpRepository, runs app
├── config.rs            # Local TOML config (~/.config/shellout/config.toml)
├── models.rs            # Re-exports from shellout-core + TUI-only types
├── repository/          # Repository pattern for data access
│   ├── mod.rs           # Trait definitions (TransactionRepository, etc.)
│   ├── http.rs          # HTTP implementation calling shellout-server REST API
│   ├── sqlite.rs        # SQLite implementation for tests (test-only)
│   └── mock.rs          # In-memory mock for testing (test-only)
├── action.rs            # Action enum for state changes
├── input.rs             # Input handling utilities
├── tui.rs               # Terminal setup/restore
├── status.rs            # StatusMessage enum for footer feedback messages
├── picker.rs            # Generic fuzzy search picker
├── suggestion.rs        # Re-exports CategorySuggester from shellout-core
├── recurring.rs         # Re-exports RecurringDetector from shellout-core
├── history.rs           # Navigation history (jumplist)
├── sync/                # Sync modules
│   ├── mod.rs           # Re-exports, module structure
│   └── spiir.rs         # Spiir sync status display
├── filter.rs            # Inline filter state for list views
├── navigation.rs        # Navigation utilities (mouse, scroll)
├── notification.rs      # User-facing notifications (warnings/errors)
├── logging.rs           # File logging with tracing
├── utils.rs             # Utility functions
├── app/                 # App struct, main loop, handlers, keys, mouse, render
├── components/          # UI components (transactions, budget, account_panel, schedule, settings, footer)
├── modals/              # Modal dialogs (category_picker, budget_editor, schedule_editor, etc.)
└── db/                  # SQLite operations (test-only, gated behind #[cfg(test)])
```

## iOS App (pure SwiftUI HTTP client)
```
ios/
├── Package.swift                    # SPM package (for tests)
├── project.yml                      # Xcode project generation
├── ShelloutBudget/
│   ├── ShelloutBudgetApp.swift      # App entry point
│   ├── ContentView.swift            # Root view (server connection setup)
│   ├── BudgetListView.swift         # Budget categories list with month navigation, editing
│   ├── TransactionsView.swift       # Transaction list with search and filtering
│   ├── SyncedRootView.swift         # Tab view root after connection
│   ├── SyncService.swift            # HTTP client for shellout-server REST API
│   └── Models.swift                 # Data models with Codable
└── ShelloutBudgetTests/
    └── ModelTests.swift             # Unit tests for data models
```

## Key Data Flow
1. User input → Event handlers in `app/handlers/`
2. Mouse events → `app/mouse.rs`
3. Handlers create `Action` variants
4. Actions processed to update state
5. Components render based on current state
6. All data access via HTTP to shellout-server (repository pattern)
