# Suggested Commands

## Building
```bash
cargo build                    # Debug build
cargo build --release          # Release build (optimized)
```

## Running
```bash
./target/release/shellout                    # Run TUI (view transactions)
./target/release/shellout import <file.json> # Import transactions
cargo run                                     # Run debug build
cargo run -- import <file.json>              # Import with debug build
```

## Testing
```bash
cargo test                     # Run all unit tests
cargo test <test_name>         # Run specific test
cargo test -- --nocapture      # Show println output
```

## Formatting & Linting
```bash
cargo fmt                      # Format code
cargo clippy                   # Run linter
cargo clippy --fix             # Auto-fix linting issues
```

## Other Useful Commands
```bash
cargo check                    # Fast type-checking without building
cargo doc --open               # Generate and view documentation
```

## System Utilities (macOS/Darwin)
- Use `fd` instead of `find`
- Use `rg` instead of `grep`
- Use `uv` for any Python tooling if needed
