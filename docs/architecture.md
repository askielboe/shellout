# Architecture

Shellout is a single Rust TUI binary that owns a SQLite database on disk as
its source of truth. The only network operation is an explicit, user-driven
import of transactions from the Synci REST API; once data is imported,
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
                  |  synci::fetch(token)      |   one-way, explicit (Ctrl+S)
                  +-------------|-------------+
                                v
                  +---------------------------+
                  |  https://api.synci.io     |
                  |  /api/v1/banks/accounts   |
                  |  /api/v1/banks/transactions|
                  +---------------------------+
```

There is no server, no second client, no sync. The Synci client lives inside
`shellout-tui`; it makes the REST calls with a Bearer token (GET the account
list + balances, page through booked transactions), maps the result to the
import JSON format, hands it to `shellout_core::db::import_transactions`, and
the TUI re-reads from the local DB to refresh.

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
    reads.rs          load_transactions, load_accounts (balances from
                      account_balances), load_all_budgets, ...
    writes.rs         import_transactions (INSERT OR IGNORE on PK),
                      save_account_balances, save_budget,
                      set_transaction_cleared, rename_category,
                      sanitize_notes, ...
```

The `serde` derives are hard-coded (no feature gate). The `rusqlite`
dependency is the bundled SQLite with no session feature.

### `shellout-tui`

The binary. Opens a single SQLite connection via `SqliteRepository` and runs
the ratatui event loop.

```
src/
  main.rs              CLI: `import <file>`, `synci-fetch [file]`, `view`
                       (default). Resolves db_path, runs init_db, constructs
                       SqliteRepository, runs App.
  config.rs            LocalConfig (TOML at ~/.config/shellout/config.toml):
                       db_path, panel sizes, synci_token, synci_import_after,
                       synci_exclude_accounts, last_sync.
  synci/               Blocking Synci client (reqwest::blocking + json, Bearer
                       token). fetch(token) → SyncData (transactions JSON +
                       per-account balances; pages through booked transactions,
                       maps to the import JSON format).
  app/                 App struct, main loop, key handling, render.
                       trigger_sync spawns the Synci HTTP fetch on a worker
                       thread; poll_sync imports the returned transactions and
                       persists account balances synchronously on the main
                       thread, then re-reads the transaction list.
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
  import_status/       Synci-import status display (Idle / Syncing / Success /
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
derived data). The repo is queried only at startup and after a Synci import.

### Writes

Handlers call `App::enqueue_write(WriteOp::Foo{...})`. That dispatches
synchronously through `execute_write_via_repo(repo, op)` to the trait method,
which calls into `shellout_core::db::*` against the local connection.
SQLite writes against the local file are sub-ms for typical operations.

Undo/redo is handled separately via `UndoAction`s the handlers push onto
`App.undo_stack` (independent of `WriteOp`).

### Synci import

`Ctrl+S` triggers `App::trigger_sync()`:

1. Read `synci_token` from `LocalConfig`. If it starts with `op://`, resolve it
   at this point by shelling out to the `op` CLI; otherwise use it literally.
2. Spawn a worker thread that calls `synci::fetch(&token)` — Bearer-authed
   `GET /api/v1/banks/accounts` (account list + current balances), then paged
   `GET /api/v1/banks/transactions` (booked transactions only), mapping the
   result to the import JSON format. Returns a `SyncData` (transactions JSON +
   per-account balances).
3. Worker sends the result via `mpsc` to the main thread.
4. Main thread's `poll_sync()` opens a side connection, persists each
   account's current balance into `account_balances`, calls
   `shellout_core::db::import_transactions(&conn, &json)` (synchronous,
   sub-second for thousands of rows), and `reload_after_import()` re-reads
   `all_transactions` from the repo.

The Synci flow is the **only** operation that touches the network.

### Import cutover (provider switch)

Synci assigns its own transaction IDs, so the `INSERT OR IGNORE` dedup (keyed on
`id`) won't recognise transactions already imported from a previous bank-export
source — the recent overlap would re-import as duplicates. To prevent that, the
first Synci sync over a non-empty database pins `synci_import_after` (config) to
the newest existing transaction's date; `synci::fetch` then drops any transaction
dated on or before it. The boundary is persisted and fixed, so steady-state syncs
(all dated after it) are unaffected. Clear `synci_import_after` to re-import the
overlap.

### Balances and net worth

Synci supplies only a *current* balance per account, not a running balance per
transaction. Each sync writes those into `account_balances`, and
`load_accounts` reads from there. There is no per-transaction `balance` column.

Net worth is computed from the account-level balances, order-independently: for
each account, take its current balance and subtract the sum of that account's
transaction amounts dated after the end of the month being viewed, then
subtract any `next_month`-flagged amounts dated within that month. This walks
the current balance backwards to the as-of-month figure without relying on a
stored running balance.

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
| `~/.config/shellout/config.toml` | `LocalConfig`: db_path, panel sizes, `synci_token`, `last_sync` |
| `~/Library/Application Support/shellout/logs/shellout.log` | Daily rolling tracing log |

## Schema

All tables live in the single SQLite database. Created idempotently by
`init_db` at startup.

| Table | Purpose |
|---|---|
| `transactions` | Imported transactions (PK `id`, plus the columns the importer fills + `cleared` / `next_month` / `user_category` / `notes` for user edits). No per-transaction running balance — balance is tracked per account in `account_balances` |
| `account_balances` | Current balance per account (`account_name`, `balance`, `currency`, `updated_at`), populated from Synci's `/banks/accounts` `cleared` balance on each sync. Read by `load_accounts` |
| `accounts`-side | `archived_accounts`, `account_order` |
| `categories`-side | `category_order`, `hidden_categories`, `ignored_categories`, `inflow_categories`, `folded_headers` |
| `budget_allowances` | per-category, per-month budgets |
| `category_targets` | savings targets (`target-<category>` ID convention) |
| `scheduled_transactions` + `schedule_matches` | scheduled recurring payments and matches to actual transactions |
| `ignored_recurring_suggestions` | dismissed recurring-detection suggestions |
| `settings` | KV for `budget_start_date`, `buffer_target` |

TUI-local settings (panel sizes, `synci_token`, `last_sync`) live in the
TOML config, not the SQLite settings table — they don't need to travel with
the database.

## Dependencies

- `rusqlite` 0.32 (bundled SQLite, no session feature).
- `ratatui` 0.29, `crossterm` 0.28 — the TUI.
- `reqwest` 0.12 with `blocking` + `json` features — the Synci client.
- `serde` + `serde_json` — model serialization, JSON import.
- `chrono`, `rust_decimal`, `nucleo-matcher` — domain primitives.
- `color-eyre` — error reporting in the TUI binary.
- `tracing` + `tracing-subscriber` + `tracing-appender` — logging.
- `directories` — XDG / platform paths for the DB and config files.

## What the architecture is *not*

This is a deliberately small surface. For historical context on why these
things were removed, see `docs/teardown/`:

- No HTTP server. The TUI does not connect to anything except Synci.
- No multi-device or multi-user sync. The SQLite session API, the
  `changeset_log` table, the `sync_state` table, the device-ID/seq machinery,
  the `BackgroundWriter` thread, the `X-Latest-Seq` happens-before guard
  — all gone.
- No iOS / Swift client. No xcodegen. No Swift toolchain.
- No Docker image, no Kubernetes manifests, no GHCR push.
- No outbound writes. Data flows from Synci into the local DB, never the
  other way. The TUI does not push edits anywhere.

## Verification

The full local-first end-to-end flow is exercisable from any clean checkout:

```bash
# Build
cargo build --release

# Fetch transactions from Synci into a JSON file (requires synci_token in config)
./target/release/shellout synci-fetch today.json

# Import into the local DB (no network needed)
./target/release/shellout import today.json

# Run the TUI against the local DB (no network needed)
./target/release/shellout
```

`cargo nextest run --workspace` runs 1168 tests; `cargo clippy --all-features
-- -D warnings` and `cargo fmt -- --check` are both clean on the current
codebase.
