# Codebase Structure

## shellout-core (shared library)
```
shellout-core/src/
├── lib.rs           # Entry point, UniFFI scaffolding, calculate_budget_for_month()
├── models.rs        # Transaction, CategorySum, Recurrence, etc. (shared types)
├── calculations.rs  # Monthly totals, scheduled savings, category sums
├── rollover.rs      # Per-category rollover across months
├── month_utils.rs   # Month parsing, increment, decrement, months_between
├── stats.rs         # Category statistics (averages, monthly data)
└── db.rs            # SQLite operations, budget R/W with sync, UniFFI exports
```

## TUI binary
```
src/
├── main.rs              # CLI entry point, argument parsing
├── models.rs            # Data models: Transaction, Account, ScheduledTransaction, Recurrence
├── db/                  # SQLite operations (modular structure)
│   ├── mod.rs           # init_db, get_db_path, rename_category, tests
│   ├── helpers.rs       # Private helpers (decimal conversion, SQL utilities)
│   ├── accounts.rs      # Account loading, archiving, ordering
│   ├── budgets.rs       # Budget CRUD (delegates to shellout-core), category metadata
│   ├── schedules.rs     # Scheduled transactions, recurring detection
│   ├── settings.rs      # App settings, sync config, panel sizes
│   └── transactions.rs  # Transaction CRUD, bulk operations
├── repository/          # Repository pattern for database abstraction
│   ├── mod.rs           # Trait definitions (TransactionRepository, etc.)
│   ├── sqlite.rs        # SQLite implementation delegating to db/
│   └── mock.rs          # In-memory mock for testing
├── action.rs            # Action enum for state changes
├── input.rs             # Input handling utilities
├── tui.rs               # Terminal setup/restore
├── status.rs            # StatusMessage enum for footer feedback messages
├── picker.rs            # Generic fuzzy search picker
├── suggestion.rs        # Category suggestion scoring
├── recurring.rs         # Recurring transaction detection
├── history.rs           # Navigation history (jumplist)
├── sync/                # Sync modules
│   ├── mod.rs           # Re-exports, module structure
│   ├── spiir.rs         # Spiir HTTP sync - login, transaction download
│   ├── manager.rs       # SyncManager - changeset capture, background writer, apply incoming
│   └── protocol.rs      # iCloud Drive file I/O, device ID, sequence tracking
├── filter.rs            # Inline filter state for list views
├── navigation.rs        # Navigation utilities (mouse, scroll)
├── notification.rs      # User-facing notifications (warnings/errors)
├── logging.rs           # File logging with tracing
├── utils.rs             # Utility functions
├── app/
│   ├── mod.rs           # App struct and main loop
│   ├── handlers/        # Event handlers (modular)
│   ├── keys.rs          # Key binding definitions
│   ├── mouse.rs         # Mouse event handling
│   └── render.rs        # UI rendering
├── components/
│   ├── mod.rs           # Component exports
│   ├── transactions.rs  # Transaction list view
│   ├── budget.rs        # Budget/spending by category view
│   ├── account_panel.rs # Account selection panel
│   ├── schedule.rs      # Scheduled transactions view
│   ├── settings.rs      # Settings view
│   ├── category_panel.rs # Category details panel
│   └── footer.rs        # Footer component
└── modals/
    ├── mod.rs           # Modal management
    ├── category_picker.rs    # Category selection with fuzzy search
    ├── transaction_matcher.rs # Match transactions to schedules
    ├── schedule_editor.rs    # Edit scheduled transactions
    ├── budget_editor.rs      # Edit budget amounts
    ├── target_editor.rs      # Edit category targets
    └── ...                   # Other modals
```

## Key Data Flow
1. User input → Event handlers in `app/handlers/`
2. Mouse events → `app/mouse.rs`
3. Handlers create `Action` variants
4. Actions processed to update state
5. Components render based on current state
6. DB operations via `db/` modules (all re-exported from `db/mod.rs`)

## iOS App (`ios/`)
```
ios/
├── Package.swift                    # SPM package (for tests)
├── project.yml                      # Xcode project generation
├── ShelloutBudget.xcodeproj/        # Xcode project
├── Generated/                       # UniFFI-generated Swift bindings (gitignored)
├── ShelloutCore.xcframework         # Compiled Rust library (gitignored)
├── ShelloutBudget/
│   ├── ShelloutBudgetApp.swift      # App entry point
│   ├── ContentView.swift            # Root view (database picker)
│   ├── BudgetListView.swift         # Budget categories list + editing (swipe-to-edit)
│   ├── CoreBridge.swift             # Bridge: local Swift types ↔ Rust FFI (read + write)
│   ├── SyncService.swift            # iCloud sync: polling, changeset apply, device identity
│   ├── BudgetCalculator.swift       # Legacy Swift calculations (SPM tests)
│   ├── DatabaseReader.swift         # SQLite reader
│   └── Models.swift                 # Data models
└── ShelloutBudgetTests/
    ├── BudgetCalculatorTests.swift  # Unit tests for calculator
    └── ModelTests.swift             # Unit tests for data models
```
