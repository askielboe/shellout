# Shellout

Personal finance transaction viewer and categorizer.

## Quick Reference

```bash
cargo build --release          # Build
./target/release/shellout      # Run TUI (view transactions)
./target/release/shellout import <file.json>  # Import transactions
cargo test                     # Run unit tests
```

## Architecture

```
src/
  main.rs     # CLI entry point, argument parsing
  models.rs   # Transaction, JsonTransaction, Account structs
  db.rs       # SQLite operations (init, import, load, update)
  picker.rs   # CategoryPicker with fuzzy search
  app.rs      # TUI App, rendering, event handling, account panel
```

## Data Storage

- Database: `~/Library/Application Support/shellout/transactions.db` (macOS)
- Schema: `transactions` table with `id`, `account_name`, `date`, `description` (displayed as "Payee"), `category_name`, `user_category`, `amount`, `balance`, `currency`
- Original imported data preserved in `category_name`
- User edits stored separately in `user_category`

## Key Bindings (TUI)

| Key | Action |
|-----|--------|
| `j/k` | Navigate up/down (filters immediately in account panel) |
| `J/K` | Move account up/down in list (persisted) |
| `h/l` | Navigate left/right between panels |
| `d/u` | Half-page down/up |
| `g/G` | Home/End |
| `e` | Toggle account panel |
| `Tab` | Switch focus between panels |
| `Enter` | Select account (filters transactions) |
| `a` | Archive/unarchive account (in account panel) |
| `c` | Change category (opens picker) |
| `q/Esc` | Quit (or close panel/picker) |

## Import Format

Expects JSON array with PascalCase fields:
```json
[{"Id": "...", "Date": "...", "Description": "...", "Amount": -50.0, ...}]
```

IDs from JSON are used as primary keys. If missing, a deterministic hash is generated from date+amount+description+account.

## Development Notes

- Rust 2024 edition
- Uses ratatui for TUI, rusqlite for database
- Imports are idempotent (INSERT OR IGNORE on ID)
- Fuzzy search scores: prefix match > substring > character sequence
- Account panel shows accounts with most recent balance, supports filtering
- Archived accounts stored in `archived_accounts` table, shown in separate section
- Custom account order stored in `account_order` table

## Testing

Unit tests cover core business logic (24 tests):

- **models.rs**: Transaction display logic, JSON conversion, ID generation, field defaults
- **picker.rs**: Fuzzy matching algorithm, scoring logic, filter behavior, navigation

Tests do not cover TUI rendering or database operations.
