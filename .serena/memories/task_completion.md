# Task Completion Checklist

When completing a task, ensure:

## Code Quality
1. Run `cargo fmt` to format code
2. Run `cargo clippy` and fix any warnings
3. Run `cargo test` and ensure all tests pass
4. Run `cargo build` to verify compilation

## Before Committing
- Add rustdoc comments to public APIs (structs, functions, methods)
- Use Decimal for all money values
- No `.unwrap()` in event handlers
- Changes follow the Action enum pattern for state mutations

## Testing
- Add tests for new state transitions
- Tests belong in `#[cfg(test)] mod tests` blocks
- Do not test rendering of built-in ratatui widgets
