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

The shared library owns domain models, budget calculations, matching,
recurring detection, and all SQLite schema, read, and write operations.

### `shellout-tui`

The binary owns configuration, the concrete `SqliteRepository`, the Synci
client, and the ratatui event loop. `App` holds the loaded data and concrete
views; actions route mutations through `WriteOp` to the repository.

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

Handlers primarily read in-memory state. The repository loads data at startup,
after a Synci import, and when a view refresh needs current budgets, targets,
or settings.

### Writes

Handlers call `App::enqueue_write(WriteOp::Foo{...})`. That dispatches
directly to a concrete `SqliteRepository` method, which opens a connection and
calls `shellout_core::db::*`.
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

Core DB and model tests preserve both explicit-ID and synthesized-ID dedup
contracts.

## Storage layout

| Path | Purpose |
|---|---|
| `~/Library/Application Support/shellout/transactions.db` (macOS) | The SQLite database. Override via `db_path` in the config file |
| `~/.config/shellout/config.toml` | `LocalConfig`: db_path, panel sizes, `synci_token`, `synci_import_after`, `synci_exclude_accounts`, `last_sync` |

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

TUI-local settings (panel sizes, Synci configuration, `last_sync`) live in the
TOML config, not the SQLite settings table — they don't need to travel with the
database.
