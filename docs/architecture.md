# Architecture

Shellout is a single Rust TUI binary that owns a SQLite database on disk as
its source of truth. The only network operation is an explicit, user-driven
import of transactions from the Spiir bank-export API; once data is imported,
the app runs entirely offline.

## Topology

```
                  +---------------------------+
                  |  shellout-tui (ratatui)   |
                  |                            |
                  |    +-----------------+     |
                  |    | SqliteRepository |    |  reads + writes
                  |    +--------+--------+     |
                  +-------------|--------------+
                                v
                  +---------------------------+
                  |   shellout-core (lib)     |
                  |   - db::* (rusqlite)      |
                  |   - calculations / rollover|
                  |   - matching / suggestion |
                  |   - recurring / models    |
                  +-------------|-------------+
                                v
                  +---------------------------+
                  |  transactions.db (SQLite) |
                  |  ~/Library/Application    |
                  |    Support/shellout/      |
                  +---------------------------+

                  +---------------------------+
                  |  spiir::sync_spiir(...)   |   one-way, explicit (Ctrl+S)
                  +-------------|-------------+
                                v
                  +---------------------------+
                  |  https://mine.spiir.dk    |
                  |  /Profile/ExportAllPostings|
                  +---------------------------+
```

There is no server, no second client, no sync. The Spiir client lives inside
`shellout-tui`; it makes the three HTTP calls (CSRF-bearing login, POST
credentials, GET JSON export), hands the JSON to `shellout_core::db::
import_transactions`, and the TUI re-reads from the local DB to refresh.

## Crates

The workspace has two members.

### `shellout-core`

Pure library, no I/O beyond `rusqlite` against an already-open connection.

```
src/
  lib.rs              calculate_budget_for_month — composes calculations + rollover
  models.rs           Transaction, CategorySum, Recurrence, JsonTransaction
                      (incl. the deterministic-hash ID fallback for missing
                       JSON `Id` fields)
  calculations.rs     monthly totals, scheduled savings, per-category sums
  rollover.rs         per-category rollover across months
  month_utils.rs      "YYYY-MM" arithmetic
  stats.rs            avg-all-time, avg-12m, avg-6m, avg-3m, monthly sparkline
  matching.rs         fuzzy_score, payee_similarity (nucleo-matcher)
  suggestion.rs       category suggestion scoring
  recurring.rs        recurring-transaction detection (weekly/biweekly/...)
  db/
    mod.rs            open_readonly, open_readwrite, helpers, DbError
    schema.rs         init_db — idempotent CREATE TABLE / ALTER TABLE
    reads.rs          load_transactions, load_accounts, load_all_budgets, ...
    writes.rs         import_transactions (INSERT OR IGNORE on PK),
                      save_budget, set_transaction_cleared, rename_category,
                      sanitize_notes, ...
```

The `serde` derives are hard-coded (no feature gate). The `rusqlite`
dependency is the bundled SQLite with no session feature.

### `shellout-tui`

The binary. Opens a single SQLite connection via `SqliteRepository` and runs
the ratatui event loop.

```
src/
  main.rs              CLI: `import <file>`, `spiir-fetch [file]`, `view`
                       (default). Resolves db_path, runs init_db, constructs
                       SqliteRepository, runs App.
  config.rs            LocalConfig (TOML at ~/.config/shellout/config.toml):
                       db_path, panel sizes, Spiir credentials, last_sync.
  spiir/               Blocking Spiir client (reqwest::blocking + scraper for
                       CSRF). sync_spiir(user, pass) → JSON string.
  app/                 App struct, main loop, key handling, render.
                       trigger_sync spawns the Spiir HTTP fetch on a worker
                       thread; poll_spiir_sync imports the returned JSON
                       synchronously on the main thread and re-reads the
                       transaction list.
  components/          Budget view, Transactions view, Schedule view,
                       Settings view, AccountPanel, Footer.
  modals/              CategoryPicker, BudgetEditor, BulkBudgetPicker,
                       TargetEditor, ScheduleEditor, ... etc.
  repository/          Repository trait + SqliteRepository (prod) +
                       MockRepository (test-only).
  write_queue.rs       WriteOp enum + execute_write_via_repo (synchronous
                       dispatch through the Repository trait — no threads,
                       no seq tracking).
  db/                  Thin shellout-core wrappers (color_eyre error mapping).
  import_status/       Spiir-import status display (Idle / Syncing / Success /
                       Error + relative-time formatting).
  history.rs           Navigation jumplist (Ctrl+O / Ctrl+I).
  picker.rs            FuzzyPicker widget.
  action.rs            Action enum (state changes go through actions).
  state.rs             AppState.
  ...
```

## Data flow

### Startup

1. `LocalConfig::load()` reads `~/.config/shellout/config.toml` (or defaults).
2. `LocalConfig::db_path()` resolves either the explicitly configured path or
   the platform default (`~/Library/Application Support/shellout/transactions.db`
   on macOS via the `directories` crate).
3. `shellout_core::db::init_db(&conn)` runs idempotent `CREATE TABLE IF NOT
   EXISTS` / `ALTER TABLE ADD COLUMN` migrations.
4. `SqliteRepository::new(db_path, config)` is constructed; the App calls
   `repo.load_transactions()`, `load_accounts()`, `load_all_budgets()`, etc.,
   and the ratatui loop starts.

### Reads

Handlers read in-memory state (`App.all_transactions`, the BudgetView's
derived data). The repo is queried only at startup and after a Spiir import.

### Writes

Handlers call `App::enqueue_write(WriteOp::Foo{...})`. That dispatches
synchronously through `execute_write_via_repo(repo, op)` to the trait method,
which calls into `shellout_core::db::*` against the local connection.
SQLite writes against the local file are sub-ms for typical operations.

Undo/redo is handled separately via `UndoAction`s the handlers push onto
`App.undo_stack` (independent of `WriteOp`).

### Spiir import

`Ctrl+S` triggers `App::trigger_sync()`:

1. Read Spiir credentials from `LocalConfig`.
2. Spawn a worker thread that calls `spiir::sync_spiir(&user, &pass)` —
   GET login page, extract CSRF token, POST credentials, GET
   `/Profile/ExportAllPostingsToJson`, return the JSON string.
3. Worker sends the result via `mpsc` to the main thread.
4. Main thread's `poll_spiir_sync()` opens a side connection, calls
   `shellout_core::db::import_transactions(&conn, &json)` (synchronous,
   sub-second for thousands of rows), and `reload_after_import()` re-reads
   `all_transactions` from the repo.

The Spiir flow is the **only** operation that touches the network.

### Dedup

`import_transactions` is idempotent on transaction ID:

- Records with an explicit `Id` field hit `INSERT OR IGNORE INTO transactions
  (id, ...)`; existing rows are not modified.
- Records without an `Id` get a deterministic synthesised ID:
  `format!("gen_{:016x}", hasher.finish())` where the hasher input is
  `date + amount.to_string() + description + account_name`. Same record → same
  ID → still dedups under `INSERT OR IGNORE`.
- The `INSERT OR IGNORE` semantic preserves user-applied edits
  (`user_category`, `cleared`, `next_month`, `notes`) on a re-import.

Dedup is the highest-priority piece of code in the codebase. It is
characterized by 12 direct tests in `shellout-core/src/db/tests.rs::
import_tests` and 27 model-level tests in `shellout-core/src/models/tests.rs`
(covering the `JsonTransaction → Transaction` conversion and the
deterministic-hash fallback).

## Storage layout

| Path | Purpose |
|---|---|
| `~/Library/Application Support/shellout/transactions.db` (macOS) | The SQLite database. Override via `db_path` in the config file |
| `~/.config/shellout/config.toml` | `LocalConfig`: db_path, panel sizes, Spiir credentials, `last_sync` |
| `~/Library/Application Support/shellout/logs/shellout.log` | Daily rolling tracing log |

## Schema

All tables live in the single SQLite database. Created idempotently by
`init_db` at startup.

| Table | Purpose |
|---|---|
| `transactions` | Imported transactions (PK `id`, plus the columns the importer fills + `cleared` / `next_month` / `user_category` / `notes` for user edits) |
| `accounts`-side | `archived_accounts`, `account_order` |
| `categories`-side | `category_order`, `hidden_categories`, `ignored_categories`, `inflow_categories`, `folded_headers` |
| `budget_allowances` | per-category, per-month budgets |
| `category_targets` | savings targets (`target-<category>` ID convention) |
| `scheduled_transactions` + `schedule_matches` | scheduled recurring payments and matches to actual transactions |
| `ignored_recurring_suggestions` | dismissed recurring-detection suggestions |
| `settings` | KV for `budget_start_date`, `buffer_target` |

TUI-local settings (panel sizes, Spiir credentials, `last_sync`) live in the
TOML config, not the SQLite settings table — they don't need to travel with
the database.

## Dependencies

- `rusqlite` 0.32 (bundled SQLite, no session feature).
- `ratatui` 0.29, `crossterm` 0.28 — the TUI.
- `reqwest` 0.12 with `blocking` + `json` + `cookies` features — the Spiir
  client.
- `scraper` 0.22 — Spiir CSRF token extraction.
- `serde` + `serde_json` — model serialization, JSON import.
- `chrono`, `rust_decimal`, `nucleo-matcher` — domain primitives.
- `color-eyre` — error reporting in the TUI binary.
- `tracing` + `tracing-subscriber` + `tracing-appender` — logging.
- `directories` — XDG / platform paths for the DB and config files.

## What the architecture is *not*

This is a deliberately small surface. For historical context on why these
things were removed, see `docs/teardown/`:

- No HTTP server. The TUI does not connect to anything except Spiir.
- No multi-device or multi-user sync. The SQLite session API, the
  `changeset_log` table, the `sync_state` table, the device-ID/seq machinery,
  the `BackgroundWriter` thread, the `X-Latest-Seq` happens-before guard
  — all gone.
- No iOS / Swift client. No xcodegen. No Swift toolchain.
- No Docker image, no Kubernetes manifests, no GHCR push.
- No outbound writes. Data flows from Spiir into the local DB, never the
  other way. The TUI does not push edits anywhere.

## Verification

The full local-first end-to-end flow is exercisable from any clean checkout:

```bash
# Build
cargo build --release

# Fetch transactions from Spiir into a JSON file (requires Spiir creds in config)
./target/release/shellout spiir-fetch today.json

# Import into the local DB (no network needed)
./target/release/shellout import today.json

# Run the TUI against the local DB (no network needed)
./target/release/shellout
```

`cargo nextest run --workspace` runs 1168 tests; `cargo clippy --all-features
-- -D warnings` and `cargo fmt -- --check` are both clean on the current
codebase.
