# Contributing to Shellout

Thanks for your interest in contributing! This guide covers everything you need to get started.

## Development Environment

### With Nix / devenv (recommended)

The project uses [devenv](https://devenv.sh) to provide a reproducible development environment with all tools pre-configured.

```bash
# Enter the dev shell
devenv shell

# Or use direnv for automatic activation
direnv allow
```

This provides: Rust stable toolchain (1.85+), `just`, `cargo-llvm-cov`, `cargo-mutants`, `cargo-nextest`, `bacon`, Swift toolchain, and `xcodegen` (macOS).

### Without Nix

Install manually:

- **Rust 1.85+** via [rustup](https://rustup.rs/)
- **[just](https://github.com/casey/just)** -- task runner (`cargo install just`)
- Optional: `cargo-llvm-cov`, `cargo-mutants`, `cargo-nextest` for coverage and testing

## Project Structure

Shellout is a Cargo workspace with three crates:

| Crate | Description |
|-------|-------------|
| `shellout-core` | Shared library -- budget calculations, DB operations (rusqlite), fuzzy matching (nucleo-matcher), category suggestion, recurring detection |
| `shellout-tui` | TUI binary (ratatui) -- HTTP thin client that talks to `shellout-server` |
| `shellout-server` | HTTP REST API server (Axum) -- owns the SQLite database, handles sync and data access |

```
shellout-core/src/     # Shared library
  lib.rs               # Entry point
  models.rs            # Shared types (Transaction, CategorySum, Recurrence, etc.)
  calculations.rs      # Monthly totals, scheduled savings, category sums
  rollover.rs          # Per-category rollover across months
  db.rs                # All SQLite operations (reads + writes)
  matching.rs          # Fuzzy matching using nucleo-matcher
  suggestion.rs        # Category suggestion scoring
  recurring.rs         # Recurring transaction detection
  ...

shellout-server/src/   # HTTP REST API
  main.rs              # CLI entry point (serve, init, seed)
  routes/              # Axum route handlers
  auth.rs              # Bearer token middleware
  ...

shellout-tui/src/      # Terminal UI
  main.rs              # CLI entry point
  app/                 # Application state, rendering, key handling
  components/          # UI components (budget view, transaction list, etc.)
  modals/              # Modal dialogs (category picker, editors, etc.)
  repository/          # Repository traits + HTTP implementation
  ...

ios/                   # iOS companion app (SwiftUI)
```

## Building and Running

```bash
just build             # Build release binaries
just run               # Run the TUI (requires shellout-server)
just server            # Run the server
```

The TUI requires a running `shellout-server`. See [README.md](README.md#running) for setup instructions.

## Testing

```bash
just test              # Run all tests (uses cargo-nextest)
just test-verbose      # Run tests with output
just check             # Format + lint + test (what CI runs)
```

### Coverage

```bash
just coverage          # HTML report, opens in browser
just coverage-check    # Verify 70% threshold
```

### Mutation Testing

```bash
just mutants           # Critical modules (~30 min)
just mutants-diff      # Recent changes only
```

## Code Style

### General

- **Rust 2024 edition**
- **Always run `cargo fmt` before committing**
- **`cargo clippy --all-features -- -D warnings`** must pass with no warnings

### Conventions

- **Money**: Always use `Decimal` (from `rust_decimal`), never `f64`
- **Errors**: Use `thiserror` for library code (`shellout-core`), `color-eyre` for the TUI app
- **Unwrap**: Never in event handlers or production code; OK in tests
- **Dead code**: Remove unused functions, methods, fields, and variants. Do not use `#[allow(dead_code)]`
- **Reuse utilities**: Check `shellout-tui/src/utils.rs` and `shellout-core/src/` before writing new calculation logic
- **Rustdoc**: Add documentation comments to public APIs (structs, functions, methods)

### Architecture Patterns

- **Actions**: State changes go through the `Action` enum -- no direct state mutation from event handlers
- **Components**: Each screen is a component in `shellout-tui/src/components/`
- **One component per file**
- **Repository pattern**: Data access uses traits (`TransactionRepository`, etc.) with HTTP and mock implementations
- **Table alignment**: Right-align numeric columns (Amount, Balance, Budget), left-align text columns (Payee, Category, Date)

## Making Changes

### Pull Request Process

1. Fork the repo and create a feature branch from `main`
2. Make your changes, following the code style above
3. Add tests for new functionality
4. Run `just check` to ensure formatting, linting, and tests pass
5. Open a PR against `main`

### PR Guidelines

- Keep PRs focused -- one logical change per PR
- Write a clear description of what changed and why
- If your change affects the budget calculation logic, run `just mutants-diff` to verify test quality
- Breaking changes to the REST API should be documented

### What to Work On

- Check open issues for bugs and feature requests
- Issues labeled `good first issue` are great starting points
- Discuss larger changes in an issue before starting work

## Running CI Locally

```bash
just ci                # Runs: format check, lint, test, coverage check
```

This matches what CI runs on every push and PR.
