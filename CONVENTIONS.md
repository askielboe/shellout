# Project Conventions

## Architecture

Shellout is a Cargo workspace with three crates:

- **`shellout-core`** -- Shared library (budget calculations, DB operations, fuzzy matching, category suggestion, recurring detection)
- **`shellout-tui`** -- TUI binary (ratatui, HTTP thin client)
- **`shellout-server`** -- HTTP REST API server (Axum, owns the SQLite database)

### Patterns

- **Component pattern**: Each screen lives in `shellout-tui/src/components/`
- **Action-based state**: All state changes go through the `Action` enum -- no direct mutation from event handlers
- **Repository pattern**: Data access uses traits (`TransactionRepository`, etc.) with HTTP and mock implementations
- **One component per file**

## Code Style

- **Money**: Always `Decimal` (from `rust_decimal`), never `f64`
- **Errors**: `thiserror` for library code (`shellout-core`), `color-eyre` for the TUI app
- **Unwrap**: Never in event handlers or production code; OK in tests
- **Dead code**: Remove unused functions, methods, fields, and variants. Never use `#[allow(dead_code)]`
- **Formatting**: Always run `cargo fmt` before committing
- **Linting**: `cargo clippy --all-features -- -D warnings` must pass
- **Rustdoc**: Add documentation comments to public APIs (structs, functions, methods)

## File Organization

- One component per file in `shellout-tui/src/components/`
- Modal dialogs in `shellout-tui/src/modals/`
- Database operations in `shellout-core/src/db.rs`
- Shared types in `shellout-core/src/models.rs`
- TUI-specific utilities in `shellout-tui/src/utils.rs`

## Table Rendering

- Right-align numeric columns (Amount, Balance, Budget)
- Left-align text columns (Payee, Category, Date)
- Align column headers with their content

## Testing

- Test state transitions, not rendering of built-in widgets
- Use `Buffer` assertions for custom widgets
- Reuse `TestTransaction` builder from `shellout-tui/src/test_utils.rs`
- Check existing utilities before writing new calculation logic
