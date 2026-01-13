# Code Style and Conventions

## Architecture Patterns
- **Component pattern**: Each screen lives in `src/components/`
- **Action-based state**: All state changes go through the `Action` enum, no direct mutation
- One component per file

## Code Style
- **Money**: Always use `Decimal` from rust_decimal, never f64
- **Errors**: Use `thiserror` for library code, `color-eyre` for app-level errors
- **Unwrap**: Never use `.unwrap()` in event handlers; ok in tests
- **No comments/docstrings**: Per user preference, do not add comments or docstrings

## File Organization
- `src/components/` - Screen components (transactions, budget, account_panel)
- `src/modals/` - Modal dialogs (category_picker, reconciliation, etc.)
- `src/app/` - Main TUI app, event handling, rendering
- `src/db.rs` - All SQLite database operations

## Testing Guidelines
- Test state transitions, not rendering of built-in widgets
- Use Buffer assertions for custom widgets
- Tests in `#[cfg(test)] mod tests` blocks within source files
