# Codebase Structure

```
src/
├── main.rs              # CLI entry point, argument parsing
├── models.rs            # Data models: Transaction, Account, ScheduledTransaction, Recurrence
├── db.rs                # SQLite operations (init, import, load, update, reconcile)
├── repository/          # Repository pattern for database abstraction
│   ├── mod.rs           # Trait definitions (TransactionRepository, etc.)
│   ├── sqlite.rs        # SQLite implementation delegating to db.rs
│   └── mock.rs          # In-memory mock for testing
├── state.rs             # Application state management
├── action.rs            # Action enum for state changes
├── input.rs             # Input handling utilities
├── tui.rs               # Terminal setup/restore
├── picker.rs            # Generic fuzzy search picker
├── utils.rs             # Utility functions
├── app/
│   ├── mod.rs           # App struct and main loop
│   ├── handlers.rs      # Event handlers
│   ├── keys.rs          # Key binding definitions
│   └── render.rs        # UI rendering
├── components/
│   ├── mod.rs           # Component trait
│   ├── transactions.rs  # Transaction list view
│   ├── budget.rs        # Budget/spending by category view
│   ├── account_panel.rs # Account selection panel
│   ├── schedule.rs      # Scheduled transactions view
│   └── footer.rs        # Footer component
└── modals/
    ├── mod.rs           # Modal management
    ├── category_picker.rs    # Category selection with fuzzy search
    ├── reconciliation.rs     # Reconciliation dialog
    ├── transaction_matcher.rs # Match transactions to schedules
    ├── header_editor.rs      # Edit budget headers
    ├── allowance_editor.rs   # Edit budget allowances
    └── schedule_editor.rs    # Edit scheduled transactions
```

## Key Data Flow
1. User input → `input.rs` → Event handlers in `app/handlers.rs`
2. Handlers create `Action` variants
3. Actions processed to update state in `state.rs`
4. Components render based on current state
