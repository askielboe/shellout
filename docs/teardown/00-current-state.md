# Phase 0 — Current State

A factual map of the architecture as it exists on `main` at branch point. No proposals; that's Phase 1's job.

## Top-level shape

Cargo workspace with three Rust crates (`Cargo.toml:2`):

| Crate | Role | Binary |
|---|---|---|
| `shellout-core` | Pure-Rust library: budget calculations, DB schema + reads + writes, sync helpers, fuzzy matching, recurring detection, category suggestion | — |
| `shellout-server` | Axum HTTP REST API on top of `shellout-core`, owns the canonical SQLite DB, talks to Spiir | `shellout-server` |
| `shellout-tui` | ratatui terminal UI, HTTP thin client of `shellout-server`; **no local DB in release builds** | `shellout` |

Plus an out-of-tree SwiftUI iOS client in `ios/` (also a pure HTTP thin client) and Kubernetes deployment manifests in `k8s/`.

```
┌──────────────┐                  ┌──────────────────────────────────┐                  ┌─────────────┐
│ shellout-tui │ ──── HTTP ────▶ │ shellout-server (Axum, port 3000) │ ──── HTTPS ────▶ │ Spiir (DK)  │
│  (ratatui)   │                  │                                   │                  │ mine.spiir.dk│
└──────────────┘                  │  ┌─────────────────────────────┐  │                  └─────────────┘
                                  │  │ SQLite (shellout.db)         │  │
┌──────────────┐                  │  │  - transactions, budgets,    │  │
│  ios/        │ ──── HTTP ────▶ │  │    schedules, categories…    │  │
│ (SwiftUI)    │                  │  │  - changeset_log (sync WAL)  │  │
└──────────────┘                  │  └─────────────────────────────┘  │
                                  └──────────────────────────────────┘
                                                  ▲
                                                  │ deployed by k8s/
                                                  │ image: ghcr.io/askielboe/shellout-server:latest
                                                  │ single replica, PVC-backed DB
```

## shellout-core (`shellout-core/src/`)

`lib.rs:1-10` declares modules: `calculations`, `db`, `matching`, `models`, `month_utils`, `recurring`, `rollover`, `stats`, `suggestion`, `sync`. The crate has an optional `serde` feature (`Cargo.toml:13-14`) gating `serde`/`serde_json` derives and `JsonTransaction` deserialization.

### Pure domain logic (no DB / no I/O)

- `calculations.rs` — monthly totals, category sums, scheduled savings
- `rollover.rs` — per-category rollover across months
- `month_utils.rs` — month parsing/arithmetic
- `stats.rs` — category averages
- `matching.rs` — `fuzzy_score`, `payee_similarity` via `nucleo-matcher`
- `suggestion.rs` — category suggestion scoring
- `recurring.rs` — recurring transaction detection
- `models.rs` — `Transaction`, `CategorySum`, `Recurrence`, `ScheduledTransaction`, `CategoryTarget`, `Account`, `JsonTransaction` (serde feature-gated)

### `shellout-core/src/db/` — all SQLite operations

- `mod.rs` — `open_readonly`, `open_readwrite`, `init_db` re-export, `load_budget_view_data` (the omnibus read used by the server's budget-view endpoint), shared helpers (`row_to_transaction`, `load_string_set`, `load_order`, `decimal_from_db`/`_to_db`), the `SYNCED_TABLES` constant (`db/mod.rs` via `pub use writes::*`), and `DbError`.
- `schema.rs` — `init_db()`: idempotent `CREATE TABLE IF NOT EXISTS` + `ALTER TABLE ADD COLUMN` migrations for every table. Tables: `transactions`, `archived_accounts`, `account_order`, `category_order`, `budget_allowances`, `hidden_categories`, `ignored_categories`, `inflow_categories`, `scheduled_transactions`, `schedule_matches`, `category_targets`, `folded_headers`, `ignored_recurring_suggestions`, `settings`, `sync_state`, `changeset_log`.
- `reads.rs` — read-side queries used by both the server's HTTP handlers and `load_budget_view_data`.
- `writes.rs` — write-side functions (`import_transactions`, `save_budget`, `update_user_category`, `set_transaction_cleared`, `rename_payee`, `save_scheduled_transaction`, `save_category_target`, `archive_account`, etc.) **plus** the `SYNCED_TABLES: &[&str]` constant (`writes.rs:14-29`) listing the 13 tables tracked by the session extension. The dedup function `import_transactions` (`writes.rs:7-51`) is `#[cfg(feature = "serde")]`-gated.
- `sync.rs` — `latest_changeset_seq()`, **`capture_changeset()`** (`db/sync.rs:23-46`): runs a closure inside a SQLite `Session` attached to every `SYNCED_TABLES` entry, returns `(T, Option<Vec<u8>>)` of (closure result, changeset bytes).
- `tests.rs` — DB unit tests.

### `shellout-core/src/sync.rs` (separate from `db/sync.rs`)

`sync.rs:7-31` — `ensure_sync_state_table()`, `apply_changeset()` (apply binary changeset with `REPLACE` conflict resolution).
`sync.rs:33-91` — device identity: `load_or_create_device_id()`, `load_next_seq()`, `save_next_seq()`, `save_device_id()` (note: `save_device_id` is explicitly documented as "Used by iOS to persist a per-install device ID").

## shellout-server (`shellout-server/src/`)

`lib.rs:1-7` declares modules: `auth`, `config`, `error`, `routes`, `server_seq`, `spiir`, `state`.

### Entry point and lifecycle

- `main.rs:10-63` — `clap` CLI with subcommands `Serve` (default), `Init`, `Seed`, `Token Generate`.
- `main.rs:66-78` — `init_db(db_path)`: opens DB, calls `shellout_core::db::init_db()`, prints a generated API key + how to run the server.
- `main.rs:80-90` — `seed_db(source, db_path)`: copies an existing DB and clears `sync_state` keys (`device_id`, `next_seq`) so the seeded copy doesn't inherit identity.
- `main.rs:92-130` — `serve()`: loads `Config` from env, optionally pulls Spiir creds, builds `AppState::with_spiir`, mounts the router with CORS, 10 MB body limit, tracing layer, binds.

### Configuration

`config.rs` — `Config` populated from env:
- `SHELLOUT_DB_PATH` (default `./shellout.db`)
- `SHELLOUT_API_KEY` (required)
- `SHELLOUT_BIND` (default `0.0.0.0:3000`)
- `SPIIR_USERNAME` / `SPIIR_PASSWORD` (optional)
- `generate_api_key()` — 32-byte URL-safe base64.

### `AppState` and the write path

`state.rs:22-33` — `AppState { db_path, write_conn: Arc<Mutex<Connection>>, api_key, seq: Arc<Mutex<i64>>, spiir_credentials }`. The `seq` is the next changeset sequence number to assign; in-memory, primed at startup from `MAX(seq) + 1 FROM changeset_log` (`state.rs:51-57`).

`state.rs:100-105` — `with_write<F, T>(f)`: serializes through the mutex, runs `f` in a `BEGIN IMMEDIATE` transaction, captures a changeset via `db::capture_changeset()`, inserts `(origin_device="server", seq, bytes)` into `changeset_log`, commits, bumps the in-memory seq.

`state.rs:168-220` — `with_write_from_client(device_id, origin_seq, bytes)`: applies an incoming client changeset. Dedup check on `(device_id, origin_seq)` against `changeset_log`. If already present, returns `ApiError::Conflict`. Otherwise applies via `shellout_core::sync::apply_changeset` and inserts into the log.

`state.rs:82-87` — `latest_seq()` returns the highest seq actually written (`*self.seq - 1`).

### Routes (`routes/mod.rs`)

`routes/mod.rs:24-46` — `api_router(state)`:

- Unauthenticated: `health` (`/health`).
- Authenticated (`auth_middleware` + `add_latest_seq_header` middleware): everything else.

The middleware `server_seq.rs::add_latest_seq_header` (`server_seq.rs:23-34`) stamps every response with `X-Latest-Seq: <state.latest_seq()>` so clients can use it as a happens-before token (used by the TUI's `BackgroundWriter` — see below).

Authenticated route modules:
- `transactions.rs` — CRUD: list, import (`/api/v1/transactions/import`), per-id PATCH (`category`, `cleared`, `next_month`, `notes`), bulk POST (`/bulk/category`, `/bulk/cleared`, `/bulk/next-month`), `/rename-payee`.
- `categories.rs` — list/delete/rename/reassign/order; per-category PATCH for `hidden`, `ignored`, `inflow`.
- `budgets.rs` — list, PUT/DELETE `/{category}/{month}`.
- `budget_view.rs` — `GET /api/v1/budget-view/{month}` → calls `shellout_core::db::load_budget_view_data` directly.
- `schedules.rs` — CRUD, `/rename-payee`, `/match`, `/matched`, `/ignored`, `/suggestions/{id}/ignore`.
- `targets.rs` — CRUD.
- `accounts.rs` — list, PATCH `/archived`, PUT `/order`.
- `settings.rs` — GET (returns `{ budget_start_date, folded_headers, buffer_target }`), PUT `/{key}`.
- `sync.rs` — `POST /api/v1/sync/push`, `GET /api/v1/sync/pull`, `GET /api/v1/sync/baseline`, `POST /api/v1/sync/spiir`.

### Sync routes (`routes/sync.rs`)

- `push` (`sync.rs:38-49`) — accepts `{ device_id, seq, changeset (base64) }`, calls `state.with_write_from_client(...)`.
- `pull` (`sync.rs:72-118`) — given `since: i64, device_id: String`, returns all `changeset_log` rows with `seq > since AND origin_device != device_id`, ordered by seq.
- `baseline` (`sync.rs:125-185`) — `VACUUM INTO` a tempfile under the write lock, strip `device_id`/`next_seq` from the copy, return as `application/octet-stream` with `X-Latest-Seq` header.
- `spiir_sync` (`sync.rs:194-207`) — pulls Spiir credentials from `AppState`, calls `spiir::sync_spiir(...)` to fetch the JSON dump, then `state.with_write(|conn| shellout_core::db::import_transactions(conn, &json_data))`.

### Spiir client (`spiir.rs`)

`spiir.rs:6-84` — `sync_spiir(username, password) -> Result<String, String>`:
- `Client::builder().cookie_store(true).user_agent(...).redirect(...)`.
- GET `https://mine.spiir.dk/log-ind` → parse HTML → extract CSRF token (`scraper` crate).
- POST `/log-ind` with form fields `Email`, `Password`, `RememberEmail=false`, `__RequestVerificationToken`.
- Heuristic success check on response URL/body (looks for "Forkert", "ugyldig", "overblik", "Log ud", "Overblik").
- GET `/Profile/ExportAllPostingsToJson` — returns the raw JSON string.

`spiir.rs:87-98` — `extract_csrf_token(html)` using `scraper::Selector::parse("input[name='__RequestVerificationToken']")`.

`spiir/tests.rs` — unit tests for the CSRF extractor (and possibly more — file present, content not read in this phase).

### Persistence layer (server-side specifics)

- `auth.rs` — bearer token middleware.
- `error.rs` — `ApiError` enum (`Db`, `BadRequest`, `Conflict`, `NotFound`, etc.).
- `server_seq.rs` — `X-Latest-Seq` middleware (see above).
- `tests/api_tests.rs` — integration test crate (axum-test).

## shellout-tui (`shellout-tui/src/`)

`main.rs:1-27` declares modules: `action`, `app`, `components`, `config`, `db` (`#[cfg(test)]`), `filter`, `history`, `input`, `logging`, `modals`, `models`, `navigation`, `notification`, `picker`, `proptests` (`#[cfg(test)]`), `recurring`, `repository`, `state`, `status`, `suggestion`, `sync`, `test_utils`, `tui`, `utils`, `write_queue`.

**No local DB at runtime.** `mod db` is `#[cfg(test)]`-gated (`main.rs:5-6`), as are `mod proptests`.

### Entry point

`main.rs:115-223` — `main()`:
1. Load `LocalConfig` from `~/.config/shellout/config.toml` (`config.rs`).
2. If no `(server_url, api_key)` configured, run `prompt_server_config` (`main.rs:60-113`): interactive prompts, `HttpRepository::health_check()` against the chosen URL+key, save to config on success.
3. Dispatch on command:
   - `import <file>` — read the file as a string, call `HttpRepository::import_transactions_raw(&json_body)` which `POST`s `text/plain` to `/api/v1/transactions/import`.
   - `view` (default) — health check, load `transactions` and all other state via `HttpRepository`, spawn a `BackgroundWriter`, build `App` with the repo and writer, run TUI.

### LocalConfig (`config.rs`)

TOML config at `~/.config/shellout/config.toml` with fields:
`server_url`, `server_api_key`, `left_panel_width`, `right_panel_width`, `spiir_username`, `spiir_password`, `last_sync`.

(Spiir credentials are present in the TUI config struct but **unused at runtime** today — Spiir sync runs on the server using `SPIIR_USERNAME`/`SPIIR_PASSWORD` env vars.)

### Repository trait + impls (`repository/`)

`repository/mod.rs` defines six traits — `TransactionRepository`, `CategoryRepository`, `BudgetRepository`, `ScheduleRepository`, `AccountRepository`, `SettingsRepository` — and a marker trait `Repository` that combines them.

Three implementations:
- `repository/http.rs` — `HttpRepository`. Only impl shipped in release builds. Wraps `reqwest::blocking::Client`, sends bearer-authenticated JSON requests. `urlenc` percent-encodes path segments.
- `repository/mock.rs` — `MockRepository`. `#[cfg(test)]` only.
- `repository/sqlite.rs` — `SqliteRepository`. `#[cfg(test)]` only — direct `shellout-core` calls.

### `write_queue.rs` (~800 lines)

`write_queue.rs:18-`… — `pub enum WriteOp { ... }` with ~25 variants for every mutation the TUI can request (e.g. `SetCleared`, `UpdateUserCategoryBulk`, `RenamePayee`, `SaveBudget`, `SaveTarget`, `SaveSchedule`, `SetArchived`, `SaveAccountOrder`, etc.).

`write_queue.rs:183-` — `pub struct BackgroundWriter`. Spawns a worker thread, accepts `WriteOp`s via an mpsc channel, executes them through HTTP, tracks the latest acked `X-Latest-Seq`. The TUI applies the mutation optimistically to its in-memory state, fires the `WriteOp`, and uses `latest_acked_seq` as a happens-before token for background reloads (rejects stale snapshots whose seq is below the latest ack).

`write_queue.rs:284` — `parse_latest_seq(resp)` reads the `X-Latest-Seq` HTTP header.

`write_queue.rs:672` — `execute_write_via_repo(repo, op)` — synchronous fallback used in tests and when no `BackgroundWriter` is wired in.

`write_queue.rs:751` — `ReloadData` / `ReloadOutcome` types for background reload result handling.

### TUI sync module (`sync/mod.rs`, `sync/spiir.rs`)

Despite the name, this is **status display only**, not sync logic:
- `SyncStatus` enum (`Idle`, `Syncing { started }`, `Success { timestamp, imported }`, `Error { message }`).
- `SyncState` (status + `last_sync: Option<DateTime<Local>>`).
- `format_relative_time(ts)` — "5m ago", "3h ago", etc.

The TUI does **not** poll the server for peer changesets. There is no `SyncManager` in the actual code (CLAUDE.md's mention of one is stale — see §"Claimed vs. actual" below). The only sync-shaped HTTP flow from the TUI is:
1. Writes via `BackgroundWriter` (POST/PATCH/PUT/DELETE) which return `X-Latest-Seq`.
2. Reloads via `HttpRepository` which also expose `X-Latest-Seq` and are gated on monotonic seq order.
3. Optional explicit Spiir sync via `Ctrl+S` (per the keybindings table in CLAUDE.md) — handler calls `POST /api/v1/sync/spiir` on the server.

### App, components, modals, handlers

`app/mod.rs` — `App` struct + main loop. References `BackgroundWriter` (`mod.rs:38-39,108,159`).
`app/handlers/{budget,category,navigation,rename,schedule,search}.rs` — convert keypresses into `WriteOp`s, optimistic local updates, dispatch through `App::execute_write_via_repo` or the background writer.
`components/`, `modals/` — pure UI on `App` state, no I/O of their own.

## ios/ (SwiftUI client)

Pure HTTP thin client, no Rust FFI, no Swift→Rust bridge of any kind (confirmed by `rg` in earlier scoping: zero references to `ios/`, `swift`, or `Package.swift` from Rust sources or `Cargo.toml`).

Source files: `ShelloutBudgetApp.swift`, `ContentView.swift`, `SyncedRootView.swift`, `BudgetListView.swift`, `BudgetListViewModel.swift`, `TransactionsView.swift`, `TransactionsViewModel.swift`, `SchedulesView.swift`, `SchedulesViewModel.swift`, `MonthPageStore.swift`, `SyncService.swift`, `SyncServiceProtocol.swift`, `Models.swift`, `Formatting.swift`, `Helpers.swift`, `TransactionListComponents.swift`, `TransactionMutating.swift`.

Tests under `ios/ShelloutBudgetTests/` (XCTest), runnable via `swift test --package-path ios` per `Package.swift`.

Project files: `ShelloutBudget.xcodeproj/project.pbxproj` (manually maintained), `project.yml` (xcodegen).

## Build, dev, CI, deploy

### Workspace `Cargo.toml`

`Cargo.toml:1-3` — members `["shellout-core", "shellout-tui", "shellout-server"]`, resolver "3".
`Cargo.toml:9-23` — workspace deps. Notably:
- `rusqlite = { version = "0.32", features = ["bundled", "session"] }` — the `session` feature is what enables `capture_changeset`/`apply_changeset` in `shellout-core/src/db/sync.rs` and `sync.rs`.
- `reqwest = "0.12"` — both server (for Spiir) and TUI (for HTTP repo) depend on it.

### `devenv.nix`

```
languages.rust.enable = true; (stable channel + clippy/rustfmt/rust-analyzer/llvm-tools)
packages = [ just cargo-llvm-cov cargo-nextest bacon pkg-config openssl ]
  + on Darwin: [ apple-sdk xcodegen ]
languages.swift.enable = true;
```

The Darwin-only inputs (`apple-sdk`, `xcodegen`) and `languages.swift.enable = true` exist solely for iOS development. No `processes.shellout-server` is defined; `devenv up` is not used to start the server during development (`just server` runs it via `cargo run -p shellout-server`).

### `justfile`

Recipes:
- Dev: `dev` (bacon), `build`, `run` (TUI), `server`.
- Quality: `test`, `test-verbose`, `fmt`, `fmt-check`, `lint`, `check`, `ci`.
- Coverage: `coverage`, `coverage-lcov`, `coverage-check`.
- iOS: `ios-test`.
- Deploy: `deploy [version]`, `deploy-build`, `deploy-rollout`, `deploy-apply`, `deploy-logs`, `deploy-status` — all wrap `k8s/build-and-deploy.sh` or `kubectl`.
- Housekeeping: `clean`.

### CI (`.github/workflows/ci.yml`)

Three jobs, all on `ubuntu-latest`, Rust toolchain via `dtolnay/rust-toolchain@stable`:
1. `fmt` — `cargo fmt -- --check`.
2. `clippy` — `cargo clippy --all-features -- -D warnings`, sccache.
3. `test` — `cargo nextest run`, sccache.

No iOS job. No server-specific job (server builds and runs as part of the workspace). No coverage workflow checked in (only `codecov.yml` config exists at root).

### Dockerfile

Multi-stage `rust:1-bookworm` → `cargo-chef` cook of `shellout-server` only (the TUI crate's `src/main.rs` is stubbed to `fn main() {}` so its deps don't get pulled). Final image is `debian:bookworm-slim` with `shellout-server` on PATH and `EXPOSE 3000`, `ENTRYPOINT ["shellout-server", "serve"]`.

### k8s/

Six files:
- `00-namespace.yaml` — `shellout` namespace.
- `10-pvc.yaml` — PVC `shellout-data` for the SQLite DB.
- `20-deployment.yaml` — `Deployment shellout-server`, single replica (`spec.replicas: 1` with comment explaining the in-memory seq counter requires it), `image: ghcr.io/askielboe/shellout-server:latest`, `imagePullPolicy: Always`, env from `shellout-secret` (`api-key`, `spiir-username`, `spiir-password`), `/health` liveness+readiness, `arm64` node selector, mounts PVC at `/data`.
- `30-service.yaml` — service.
- `40-ingress.yaml` — ingress.
- `build-and-deploy.sh` — builds multi-arch image (`linux/arm64,linux/amd64`) via `docker buildx`, pushes `ghcr.io/askielboe/shellout-server:<VERSION>` + `:latest`, applies manifests, rollout-restarts.
- `ghcr-secret.yaml.template`, `shellout-secret.yaml.template` — templates (real secrets not in repo, per `.gitignore`).

`Dockerfile` and `k8s/` exist purely to deploy `shellout-server` to a single-node k3s cluster.

## The dedup mechanism in detail

The user named dedup as keeper #1. Locating it precisely and tracing its call sites:

**Definition.** `shellout-core/src/db/writes.rs:7-51` — `pub fn import_transactions(conn: &Connection, json_content: &str) -> Result<(usize, usize), DbError>`. `#[cfg(feature = "serde")]`.

**Algorithm.**
1. `serde_json::from_str::<Vec<JsonTransaction>>(json_content)` — parse the Spiir JSON dump.
2. For each `JsonTransaction`, call `.into_transaction()` (defined in `shellout-core/src/models.rs`) to convert PascalCase JSON into a `Transaction` with `id`.
3. `INSERT OR IGNORE INTO transactions (id, account_name, date, description, category_name, amount, balance, currency) VALUES (?1..?8)` (`writes.rs:28-41`).
4. `result > 0` → `imported += 1`; else `skipped += 1`.

The dedup is purely by transaction `id` (primary key). The `id` comes from the JSON's `Id` field — no deterministic-hash fallback exists in `import_transactions`. CLAUDE.md mentions "If missing, a deterministic hash is generated from date+amount+description+account" — Phase 1 must verify whether such a fallback exists elsewhere (in `JsonTransaction::into_transaction()` in `models.rs`, perhaps) or whether the claim is stale.

**Call sites (current architecture).**

```
shellout-tui CLI `import <file>`
  ↓ HttpRepository::import_transactions_raw(json)
  ↓ POST /api/v1/transactions/import (text/plain body)
  ↓ shellout-server routes::transactions::import handler
  ↓ AppState::with_write(|conn| shellout_core::db::import_transactions(conn, &body))
  ↓ Wrapped in BEGIN IMMEDIATE + capture_changeset + log to changeset_log
```

```
shellout-tui Ctrl+S (Spiir sync)
  ↓ HTTP call to POST /api/v1/sync/spiir
  ↓ shellout-server routes::sync::spiir_sync
  ↓ spiir::sync_spiir(username, password) — fetches JSON from Spiir
  ↓ AppState::with_write(|conn| shellout_core::db::import_transactions(conn, &json_data))
```

Both paths funnel through `shellout-core::db::import_transactions`. The dedup logic itself is server-process-independent and could be invoked directly by the TUI if it owned the local DB.

## Claimed vs. actual boundaries

`CLAUDE.md` is partly stale. Observed discrepancies (factual, not judgemental — Phase 1 may revise):

| Claim in `CLAUDE.md` | Reality |
|---|---|
| TUI module layout lists files like `src/db/budgets.rs`, `src/db/schedules.rs`, etc. | These exist as directories: `src/db/budgets/`, `src/db/schedules/` (file-plus-dir-with-tests pattern). The `mod db;` line in `main.rs:5-6` is `#[cfg(test)]`-only — the TUI's `db/` tree exists only for tests. |
| "**HTTP sync polling**: TUI polls the server for peer changesets every 30s via `SyncManager`. The `SyncManager` is stored as `Option<Arc<SyncManager>>` on both `AppConfig` and `App`." (user memory note) | No `SyncManager` exists in the code. `rg 'SyncManager'` returns zero hits. The TUI's `sync/` module is status display only (`SyncStatus`/`SyncState`/`format_relative_time`). The closest live concept is `BackgroundWriter` in `write_queue.rs`, which is write-side only — it does not pull peer changesets. |
| "Architecture: `shellout-tui` -- TUI binary application (HTTP thin client, requires running shellout-server)" | Accurate. |
| "shellout-core/src/db.rs" | `db` is a directory: `mod.rs`, `schema.rs`, `reads.rs`, `writes.rs`, `sync.rs`, `tests.rs`. |
| "shellout-core/src/sync.rs" | Exists as a file (correct) **and** has a `sync/tests.rs` test sibling under `sync/`. |
| iOS file list mentions `BudgetListView.swift`, `TransactionsView.swift`, `SyncService.swift`, `Models.swift`, plus tests | Mostly accurate, but the actual iOS tree is larger: also includes ViewModels (`BudgetListViewModel`, `TransactionsViewModel`, `SchedulesViewModel`), `MonthPageStore`, `SchedulesView`, `Formatting`, `Helpers`, `TransactionListComponents`, `TransactionMutating`, and many test files. |
| "Imports are idempotent (INSERT OR IGNORE on ID)" — and: "If missing, a deterministic hash is generated from date+amount+description+account" | First half confirmed (`writes.rs:28-41`). Second half: not visible in `import_transactions` itself. Whether `JsonTransaction::into_transaction()` (in `models.rs`) synthesizes IDs when the JSON `Id` field is absent is **unverified** and goes in Phase 1's "to confirm" pile. |
| The TUI's local config has only "panel sizes, sync config" and synced settings live on the server | Accurate, but `spiir_username` / `spiir_password` are in the TUI's `LocalConfig` struct (`config.rs:21-22`). They are not currently used at runtime by the TUI — Spiir creds live in the server env. |

## Build/Nix structure summary

- **Workspace builds with `cargo`** — `cargo build --release` produces `target/release/shellout` (TUI) and `target/release/shellout-server`. The `shellout-core` library is consumed by both.
- **`devenv shell`** brings up the Rust toolchain + Swift toolchain + `just`, `bacon`, `cargo-llvm-cov`, `cargo-nextest`, `xcodegen`, `apple-sdk`. No declared processes (`processes.*` block is absent).
- **CI runs only Rust checks** — no iOS, no server-specific path, no coverage gate enforced in CI.
- **Deployment**: image built locally with `docker buildx`, pushed to GHCR, applied to a single-node k3s cluster.
- **`rusqlite` `session` feature** is enabled workspace-wide and is the substrate for all sync-related logic (`capture_changeset`, `apply_changeset`, `Session::new`, `conn.apply_strm`).

## Open factual questions for Phase 1

These cannot be settled by reading the code alone or are deferred to Phase 1's inventory pass. They are listed here so they are not lost.

1. Does `JsonTransaction::into_transaction()` (in `shellout-core/src/models.rs`) compute a deterministic-hash fallback when the JSON `Id` field is absent? If yes, the dedup story is two-layered and the model logic is itself a keeper. CLAUDE.md asserts this exists; the dedup function does not show it.
2. Does anything other than sync (`push`, `pull`, `baseline`, the server's `with_write` log insert) read from or write to `changeset_log`? Quick `rg 'changeset_log'` across the workspace should answer it definitively in Phase 1.
3. Does the `iOS` client's `SyncService` perform any operation the server doesn't already expose to the TUI? (I.e. is there *any* logic that lives only in Swift?) Phase 1.5 needs this answered before deletion.
4. The `transactions/` directory at the workspace root contains two large JSON files (`alle-poster-2025-11-19.json`, `alle-poster-2026-01-14.json`) — presumably Spiir dumps used for offline imports. They are not referenced from any code I read in Phase 0; Phase 1 should confirm via `rg` that they are sample data only, not consumed by build/tests.
5. The TUI's `LocalConfig::spiir_username/spiir_password` fields are present but unused at runtime. Are they read by anything? (If not, they are inert today and become live in the target architecture.)
