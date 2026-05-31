# Phase 1 — Keepers, Demolition, Entanglements

The crux phase. The keeper inventory is the safeguard against silent loss.

Read with Phase 0 (`docs/teardown/00-current-state.md`) at hand — pointers below assume that map. The four lists are A) demolition zone, B) keepers, C) entanglements, D) uncertain — needs human judgment.

## Phase 0 open questions, now resolved

These were factually open at end of Phase 0; they are settled before the lists start so the rest of this doc rests on them.

1. **Does `JsonTransaction::into_transaction()` synthesise a deterministic ID when JSON `Id` is missing?** YES. `shellout-core/src/models.rs:493-504`:

   ```rust
   let id = self.id.unwrap_or_else(|| {
       let mut hasher = DefaultHasher::new();
       self.date.hash(&mut hasher);
       self.amount.to_string().hash(&mut hasher);
       self.description.as_deref().unwrap_or("").hash(&mut hasher);
       self.account_name.as_deref().unwrap_or("").hash(&mut hasher);
       format!("gen_{:016x}", hasher.finish())
   });
   ```

   The dedup story is two-layered: model-level ID synthesis (`gen_<hex>`) when JSON `Id` is absent, then `INSERT OR IGNORE` on PK. Both are keepers. Caveat: `DefaultHasher` is Rust's `SipHash-1-3` with a per-version seed — IDs are stable within a Rust toolchain version but may shift across upgrades. That is a pre-existing behaviour; preserve it exactly, do not "fix" it during teardown.

2. **Does anything other than sync touch `changeset_log`?** NO. `rg 'changeset_log'` finds 27 hits, all in: `shellout-core/src/db/{sync.rs, schema.rs}`, `shellout-server/src/{state.rs, main.rs, routes/sync.rs}`, and `shellout-server/tests/api_tests.rs`. No business read or write touches the table. It is pure demolition.

3. **Does the iOS `SyncService` invoke any server endpoint the TUI does not?** NO. iOS `SyncService.swift` exposes 16 public methods, all a strict subset of the TUI's `HttpRepository` surface. The only endpoint heavily used by iOS but not by the TUI is `GET /api/v1/budget-view/{month}` (the TUI loads transactions + computes locally). No iOS-only server-side logic exists.

4. **Is `transactions/*.json` referenced from build/tests/code?** NO. `rg 'alle-poster|transactions/alle'` returns zero hits. It's a user data dump dir colocated with the repo for convenience. Untouched by every phase.

5. **Is `LocalConfig::spiir_username`/`spiir_password` read by anything that calls Spiir?** NO. Only writes: `repository/http.rs::save_server_setting` persists the values, `config/tests.rs` exercises round-tripping. No code reads them to drive a Spiir fetch. They are dormant fields today and become live in Phase 3.

---

## List A — Demolition zone

Removable when the keepers are safe. Each entry is "purpose served by this code in current architecture" → after teardown that purpose no longer exists.

### Whole-component removals

| Path | What it is | Why it goes |
|---|---|---|
| `shellout-server/` (entire crate) | Axum HTTP server, single-replica stateful service | No client/server split survives |
| `ios/` (entire dir, incl. `Package.swift`, `project.yml`, `.xcodeproj/`) | SwiftUI iOS client, pure HTTP thin client | No Swift client survives. Confirmed strict subset of TUI capability (Phase 0 §iOS, this doc Q3) |
| `k8s/` (all manifests + `build-and-deploy.sh` + secret templates) | Kubernetes deployment for `shellout-server` | No server to deploy |
| `Dockerfile`, `.dockerignore` | Multi-stage build image for `shellout-server` | Same |

### TUI-side removals (HTTP-coupled)

| Path | What | Why |
|---|---|---|
| `shellout-tui/src/repository/http.rs` (`HttpRepository`) | Sole release-build `Repository` impl, all HTTP wrappers | TUI talks to local DB directly; replaced by ungating `repository/sqlite.rs` |
| `shellout-tui/src/write_queue.rs` (whole file, ~806 lines) | `WriteOp` enum, `BackgroundWriter` thread, `execute_write_via_repo` dispatcher, `parse_latest_seq`, `WriteError`, `ReloadData`/`ReloadOutcome` seq-tracking | Every line is HTTP-shaped: enum maps to HTTP calls, writer fires HTTP, seq tracking is a server header. With writes synchronous and local, this whole layer disappears. Undo/redo does NOT use `WriteOp` (it has its own `UndoAction` enum in the handlers) — confirmed by `rg`. Handlers will call `repo` methods directly after teardown |
| `shellout-tui/src/main.rs::prompt_server_config` (lines 60-113) | Interactive prompt for server URL + API key, with HTTP health check | No server to connect to |
| `shellout-tui/src/main.rs` `view`-branch HTTP wiring (lines 144-205) | `HttpRepository::new(...)`, `BackgroundWriter::new(...)`, the `AppConfig.writer` field setup | Replaced by `SqliteRepository` + direct calls |
| `shellout-tui/src/config.rs::{server_url, server_api_key, server_config(), set_*}` | TUI's persisted server URL / API key in `LocalConfig` | No server. Replaced by a `db_path: Option<String>` (default: standard location) |
| `shellout-tui` settings-view fields for server URL / API key + `Settings::set_server_config` and friends | UI for editing server connection | No server connection |
| `shellout-tui` `Ctrl+S` Spiir handler if it currently POSTs to `/api/v1/sync/spiir` | HTTP trigger of server-side Spiir sync | Becomes a direct call to the local Spiir client + local import |

### shellout-core sync code

| Path | What | Why |
|---|---|---|
| `shellout-core/src/db/sync.rs` (`capture_changeset`, `latest_changeset_seq`) | SQLite session-API changeset capture + sync-seq read | No sync remains; nothing wraps writes anymore |
| `shellout-core/src/sync.rs` (whole module: `ensure_sync_state_table`, `apply_changeset`, `load_or_create_device_id`, `load_next_seq`, `save_next_seq`, `save_device_id`, `uuid_v4`) | Device identity, seq, changeset apply | Single-node, no peers, no device IDs |
| `shellout-core/src/db/writes.rs:14-29` — `pub const SYNCED_TABLES: &[&str]` | List of tables attached to a `Session` for changeset capture | Capture is gone |
| `shellout-core/src/db/schema.rs:170-189` — `changeset_log` table + `sync_state` table `CREATE TABLE IF NOT EXISTS` | Sync persistence | No sync |
| `rusqlite` `session` feature (workspace `Cargo.toml:10`) | Substrate for `Session::new` / `conn.apply_strm` | Only sync used it |

### Build / dev tooling

| Path | What | Why |
|---|---|---|
| `devenv.nix:17-20` — `lib.optionals stdenv.isDarwin [ apple-sdk xcodegen ]` | macOS-only inputs serving iOS dev | No iOS |
| `devenv.nix:22` — `languages.swift.enable = true` | Swift toolchain | No Swift |
| `justfile:21-23` — `server` recipe (`cargo run -p shellout-server`) | Run the server in dev | No server |
| `justfile:66-103` — `ios-test`, `deploy`, `deploy-build`, `deploy-rollout`, `deploy-apply`, `deploy-logs`, `deploy-status` | iOS test runner + Kubernetes deploy recipes | No iOS, no k3s |
| `Cargo.toml:2` — `"shellout-server"` workspace member | Workspace inclusion | Crate is gone |

### Doc removals / rewrites

| Path | Action |
|---|---|
| `CLAUDE.md` | Strip iOS section (~lines around the "iOS App" heading), shellout-server section, sync-related notes, "TUI is HTTP thin client" claim. Replace file-layout TUI section. Phase 1.5 strips iOS only; Phase 4 strips server/sync; Phase 5's `docs/architecture.md` is canonical from then on |
| `README.md` | Same staged updates |
| `CONTRIBUTING.md` | Drop server/iOS-specific notes |
| `.serena/memories/*.md` | Out of scope of any phase (Serena's own memory file). Leave alone unless it materially misleads — verify in Phase 5 |
| `codecov.yml` | Check that no path filter targets `shellout-server/` or `ios/`; trim if it does |

### Tests

| Path | Action |
|---|---|
| `shellout-server/tests/api_tests.rs` (3807 lines) | Goes with the crate. **But:** Phase 2 must enumerate which assertions test logic that lives in `shellout-core` and is not covered by an in-crate test. Those scenarios get characterization tests in `shellout-core` *before* Phase 4 deletes this file |
| `shellout-core/src/db/sync` tests, `shellout-core/src/sync/tests.rs` | Demolition (test the removed code) |
| `ios/ShelloutBudgetTests/` | Demolition with the iOS app |

### What is NOT demolition (call out the surprises)

- The `Repository` trait family in `shellout-tui/src/repository/mod.rs`. The HTTP impl is demolition; the trait set is keeper-shaped (see B6/C2). Don't sweep it into the demolition column.
- `shellout-tui/src/sync/` module is keeper despite the name — see B12.
- `shellout-core/src/db/load_budget_view_data` is keeper-default in Phase 1 — see D3.

---

## List B — Keepers (in their target home)

For each: current location → target location, dependencies, current test coverage, notes.

### B1 — Spiir client (HIGHEST PRIORITY KEEPER #2)

- **Current:** `shellout-server/src/spiir.rs` — `pub async fn sync_spiir(username, password) -> Result<String, String>`, `pub fn extract_csrf_token(html) -> Result<String, String>`. Async over `reqwest::Client`. ~95 lines. Plus `shellout-server/src/spiir/tests.rs` covering CSRF extraction.
- **Target:** `shellout-tui/src/spiir/{mod.rs,tests.rs}`. The TUI already depends on `reqwest` with `blocking` + `json` features (`shellout-tui/Cargo.toml:22`). Rewrite to blocking — main.rs is sync, no `tokio` runtime, and the import + UI flow is naturally synchronous. The single Spiir GET/POST/GET sequence does not need async.
- **Why not `shellout-core`:** core has no `reqwest` dep and is intentionally I/O-free. Putting the client in core would either pull `reqwest` into a pure-logic crate or require a feature gate. Cleaner to keep core I/O-free and let the TUI own the HTTP-of-Spiir.
- **Why not a separate `shellout-spiir` crate:** YAGNI — single caller, ~100 lines.
- **Dependencies:** `reqwest::blocking::Client` (already in TUI deps), `scraper = "0.22"` (currently in server Cargo.toml; add to TUI Cargo.toml).
- **Current coverage:** `spiir/tests.rs` (server-side) — needs to come over too. Phase 2 should add a characterization test using a recorded fixture of the Spiir login page HTML and the JSON dump (the latter can be a trimmed real export).

### B2 — Import dedup (HIGHEST PRIORITY KEEPER #1)

- **Current:** `shellout-core/src/db/writes.rs:7-51` — `import_transactions(conn, json_content) -> (imported, skipped)`. `#[cfg(feature = "serde")]`-gated. Plus the deterministic-hash fallback in `shellout-core/src/models.rs:497-504` inside `JsonTransaction::into_transaction()`.
- **Target:** stays in `shellout-core`. The TUI calls it directly: `let conn = shellout_core::db::open_readwrite(&db_path)?; shellout_core::db::init_db(&conn)?; shellout_core::db::import_transactions(&conn, &json_body)?`.
- **Dependencies:** `JsonTransaction`/`Transaction` (keepers, B4), `rusqlite` (keeper), `serde_json` (keeper).
- **Current coverage:** Unknown — must check `shellout-core/src/db/tests.rs` in Phase 2 and add characterization tests for the cases listed in the plan (duplicate same-ID, overlap, missing-ID hash fallback, malformed/partial JSON, empty input).

### B3 — Schema init and all non-sync DB ops

- **Current:** `shellout-core/src/db/{mod.rs, schema.rs, reads.rs, writes.rs}` — every read, every write that is not session/changeset-related.
- **Target:** stays in `shellout-core`. Only the sync-coupled bits (B's del entries above, plus `SYNCED_TABLES` constant, `changeset_log` and `sync_state` `CREATE TABLE` lines) leave.
- **Coverage:** `shellout-core/src/db/tests.rs` — keep, run, must stay green through every phase.

### B4 — Domain models

- **Current:** `shellout-core/src/models.rs` — `Transaction`, `JsonTransaction`, `CategorySum`, `Recurrence`, `ScheduledTransaction`, `CategoryTarget`, `Account`. The `serde` derives are feature-gated; `JsonTransaction::into_transaction()` (with the deterministic hash) is gated too.
- **Target:** stays. The `serde` feature stays gated — see D5 for a simplification option.
- **Notes:** none of these types are Swift-only or HTTP-shaped. The PascalCase serde rename on `JsonTransaction` is for the Spiir JSON format and remains relevant.

### B5 — All pure-logic shellout-core modules

`calculations.rs`, `rollover.rs`, `month_utils.rs`, `stats.rs`, `matching.rs`, `suggestion.rs`, `recurring.rs`, plus the `BudgetMonthResult` / `calculate_budget_for_month` in `lib.rs`. None of these touch I/O. All stay, untouched. Their existing tests stay green.

### B6 — Local-DB repository implementation

- **Current:** `shellout-tui/src/repository/sqlite.rs` — `SqliteRepository`, `#[cfg(test)]`-gated. Implements all six trait families against `shellout-core::db::*`.
- **Target:** ungate (`#[cfg(test)]` → remove the gate). It becomes the sole prod `Repository` impl.
- **Dependencies:** the `Repository` trait family in `repository/mod.rs` (B7), `shellout-core::db::*` (B3), `rusqlite` (which today is `#[cfg(test)]`-dependency on `shellout-tui` — Phase 3 promotes it to a regular dep).
- **Coverage:** existing `#[cfg(test)]` tests on it must keep passing once ungated. Phase 2 should pick a small set of these tests and verify they run in the new context.

### B7 — `Repository` trait family

- **Current:** `shellout-tui/src/repository/mod.rs` — `TransactionRepository`, `CategoryRepository`, `BudgetRepository`, `ScheduleRepository`, `AccountRepository`, `SettingsRepository`, `Repository` marker.
- **Target:** stays, at least through Phase 3. See D2 for whether to keep or fold it in Phase 4.

### B8 — `MockRepository`

- **Current:** `shellout-tui/src/repository/mock.rs`, `#[cfg(test)]`-only.
- **Target:** stays unchanged for test code.

### B9 — `UndoAction` enum and undo/redo machinery

- **Current:** `UndoAction` lives in `shellout-tui/src/app/handlers/` (used in `category.rs`, `mod.rs`'s `execute_undo`/`execute_redo`/`apply_undo_action`). `App::push_undo`, `App::undo_stack`, `App::redo_stack`. Separate from `WriteOp` — undo records semantic inverse, not the HTTP op.
- **Target:** stays. Handlers continue to push `UndoAction`s. The write side that an undo triggers becomes a direct repo call instead of a `WriteOp` enqueue.
- **Coverage:** `app/tests.rs` has 18+ assertions on undo behaviour (`rg WriteOp:: ... | wc -l` of 137 hits comes from handlers + tests; undo is the longer-lived concept).

### B10 — Navigation history

- **Current:** `shellout-tui/src/history.rs` — `NavigationSnapshot`, `NavigationHistory` (Ctrl+O / Ctrl+I jumplist). Has its own tests.
- **Target:** stays unchanged. Nothing to do.

### B11 — TUI's LocalConfig

- **Current:** `shellout-tui/src/config.rs` — `LocalConfig` with `server_url`, `server_api_key`, `left_panel_width`, `right_panel_width`, `spiir_username`, `spiir_password`, `last_sync`.
- **Target:** shed `server_url`/`server_api_key`/`server_config()` and the `prompt_server_config` flow. Add `db_path: Option<String>` (default: `~/Library/Application Support/shellout/transactions.db`, derived via `directories` crate which is already a TUI dep). Keep panel sizes, Spiir creds (now LIVE — see B14), `last_sync`.

### B12 — TUI sync status display

- **Current:** `shellout-tui/src/sync/{mod.rs, spiir.rs}` — `SyncStatus` enum (Idle / Syncing / Success / Error), `SyncState`, `format_relative_time`. Despite the directory name, it is purely status display.
- **Target:** stays. The status display is still relevant: a Spiir import takes time, the footer should show progress + last-success timestamp. Naming is misleading (no actual "sync" happens after teardown) — rename in Phase 4 polish if convenient (e.g. `shellout-tui/src/import_status/`), but that is optional.

### B13 — The TUI's `shellout import <file>` command

- **Current:** `shellout-tui/src/main.rs:130-143`. Today reads a file, POSTs to `/api/v1/transactions/import` via `HttpRepository::import_transactions_raw`.
- **Target:** same CLI surface, body becomes `let conn = shellout_core::db::open_readwrite(&db_path)?; shellout_core::db::init_db(&conn)?; let (imported, skipped) = shellout_core::db::import_transactions(&conn, &json_body)?;`.
- **Status:** mechanical rewrite in Phase 3.

### B14 — TUI's Spiir trigger (Ctrl+S handler)

- **Current:** somewhere in `shellout-tui/src/app/` a Ctrl+S handler currently fires a request that ends in `POST /api/v1/sync/spiir`. Phase 3 must find the exact handler.
- **Target:** the handler calls `spiir::sync_spiir(&cfg.spiir_username, &cfg.spiir_password) → import_transactions(&conn, &json)`, updates `SyncState` for the footer, persists `last_sync` to config.

### B15 — TUI startup sequence

- **Current:** `shellout-tui/src/main.rs::main()`'s `view` branch loads ~14 different `repo.load_*` calls (transactions, accounts, schedules, panel sizes, budget start date, etc.).
- **Target:** identical sequence, against a `SqliteRepository` instead of `HttpRepository`. No behaviour change. Schema init via `shellout_core::db::init_db()` happens before any `load_*`.

### B16 — Test infrastructure

- `shellout-tui/src/test_utils.rs` — keeper.
- `shellout-tui/src/proptests.rs` (`#[cfg(test)]`) — keeper.
- `shellout-tui/src/db/` tree (`#[cfg(test)]`) — currently wraps `shellout-core::db::*` for test fixtures. Phase 3 decides whether this stays as a test helper or merges with the prod path; default: keep as test-only helper since it already exists, but reassess if it has no callers post-extraction.

### B17 — Logging, TUI, picker, modals, components, state, action, etc.

Everything in `shellout-tui/src/` not explicitly named in List A or D is a keeper, untouched by the teardown. Specifically:
`app/`, `components/`, `modals/`, `models.rs`, `picker.rs`, `tui.rs`, `logging.rs`, `notification.rs`, `status.rs`, `filter/`, `input/`, `navigation/`, `action.rs`, `state.rs`, `suggestion.rs` (re-export), `recurring.rs` (re-export), `utils/`.

### B18 — CI infrastructure

`.github/workflows/ci.yml` stays. The three jobs (`fmt`, `clippy`, `test`) continue to work — they don't reference iOS or the server crate explicitly, just the workspace. With the workspace shrinking, they run faster and cover less, but they keep working unchanged.

`.github/PULL_REQUEST_TEMPLATE.md`, `.github/ISSUE_TEMPLATE/`, `SECURITY.md`, `LICENSE` — all keepers, untouched.

### B19 — devenv core inputs

`devenv.nix` keeps: `cachix.enable`, `languages.rust.*`, the non-Darwin parts of `packages` (`just`, `cargo-llvm-cov`, `cargo-nextest`, `bacon`, `pkg-config`, `openssl`), `enterShell`. Removes only Swift + Darwin-iOS-only inputs (List A).

---

## List C — Entanglements

These are where the keeper and the demolition share a line of code, a function, or a module. They need a clean cut, not a straight delete.

### C1 — `write_queue.rs` is monolithic but cleanly cuttable

The 806-line file mixes: the `WriteOp` enum (demolition), the `BackgroundWriter` thread (demolition), `execute_write_via_repo` (demolition: it is a giant `match WriteOp { ... } => repo.foo()`), `ReloadData`/`ReloadOutcome` (demolition: seq-tracking).

The handlers in `app/handlers/*.rs` import `WriteOp` and call `self.queue_write(WriteOp::Foo{...})` (or similar). When `WriteOp` dies, every callsite changes to `self.repo.foo(...)` directly. The signature change is small (~25 handler files × a few sites each), but it touches every handler.

**Cut strategy (Phase 3 + 4):**

- Phase 3 introduces a `repo: &dyn Repository` field on App that the handlers can use directly (today `App` already has access to a `repo` via `AppConfig`).
- Phase 3 leaves `WriteOp` + `BackgroundWriter` in place; handlers may opportunistically switch one or two sites to direct calls for the test, but most stay on `WriteOp` until Phase 4.
- Phase 4 mass-rewrites the handler callsites: `self.queue_write(WriteOp::SetCleared{id, cleared})` → `self.repo.set_cleared(&id, cleared)?` (with appropriate error handling — for which see C5).
- Phase 4 then deletes `write_queue.rs`.

The mass rewrite is mechanical but tedious. Lean on `rg WriteOp::` to enumerate every call site (137 matches outside tests; smaller in non-test code).

### C2 — `shellout-core::db::*` writes are clean of capture_changeset

Verified: capture_changeset wraps writes only at the server boundary (`shellout-server/src/state.rs::with_write` calls `db::capture_changeset(conn, f)`). Inside `shellout-core::db::writes.rs` no function references it. So the writes are clean keepers; only the wrapper is demolition. **No surgery inside `shellout-core::db::writes.rs` is required.**

### C3 — `state.rs::with_write` and friends

`shellout-server/src/state.rs` mixes: write-mutex + transaction (keeper-shaped but unnecessary in a single-process TUI), capture_changeset wrapping (demolition), changeset_log insert (demolition), seq counter (demolition), `with_write_from_client` (pure demolition).

The TUI's local-DB writes do not need a mutex (single-threaded handler loop) or BEGIN IMMEDIATE wrappers around individual writes. They just call `shellout_core::db::set_cleared(&conn, id, cleared)` and that's it. So the wrapper pattern from `state.rs` is purely server-shaped — list A swallows the whole file.

### C4 — `SqliteRepository` `#[cfg(test)]` gate

`shellout-tui/src/repository/sqlite.rs` and `shellout-tui/src/repository/mod.rs:4-11` (the `#[cfg(test)] mod sqlite;` line + re-export) are `#[cfg(test)]`-gated today. Ungating is a 4-line change. But: `rusqlite` is itself a `dev-dependencies` only in `shellout-tui/Cargo.toml:33-35`. Promoting it to `[dependencies]` is required for `SqliteRepository` to compile in release. Phase 3 handles both atomically.

### C5 — Optimistic-update + error-handling pattern

Today's handler pattern (paraphrased):
1. Apply mutation to in-memory state immediately.
2. Enqueue `WriteOp` to `BackgroundWriter`.
3. Continue handling input.
4. Errors surface later via `writer.drain_errors()` → footer notification.

Post-teardown:
1. Apply mutation to in-memory state immediately.
2. Call `repo.foo(...)` synchronously. SQLite writes on a local file are sub-ms for single rows.
3. On `Err`: revert in-memory state, surface to footer.

The "revert" step did not exist before — failure was async and handled via notification. Phase 3/4 must decide:

- (a) Treat local DB writes as infallible enough to skip the revert (panic on any error, or log + leave inconsistent state until next reload).
- (b) Implement revert paths in every handler.
- (c) Keep the optimistic-then-fire pattern but with a synchronous `repo` call instead of an enqueue: still apply state first, still call repo, on error revert by reloading the affected slice from the DB.

Default recommendation: (c). It is closest to current behaviour while removing the seq / background-thread machinery. SQLite errors on local files are rare (out-of-disk, file moved/deleted) and reload-on-error is acceptable UX for that tail.

### C6 — `main.rs`'s server-prompt flow

The `prompt_server_config` flow asks for URL + API key, tests `health_check()`, saves to config. Post-teardown there is no equivalent prompt; instead a one-time `ensure_db_dir_and_init()` runs at first launch (creates the data dir + opens + `init_db`). Mechanical rewrite of `main.rs` lines 60-127.

### C7 — Tests on the server that exercise shellout-core logic

`shellout-server/tests/api_tests.rs` (3807 lines) is mostly HTTP contract tests but it also exercises shellout-core business logic (category rename across tables, dedup on import, target persistence, etc.) at the HTTP layer. Some scenarios may exist *only* at this layer. Phase 2 has to enumerate which assertions test logic that `shellout-core/src/db/tests.rs` does not already cover, and characterize those in shellout-core before the file is deleted with the crate in Phase 4.

A defensible heuristic: extract characterization tests for every scenario that asserts a behaviour through the HTTP layer that is not asserted at the function layer. Don't try to mirror every endpoint test — many are pure HTTP contract noise (status codes, header shapes). The goal is "the business logic that survives keeps its existing coverage."

### C8 — iOS app uses `GET /api/v1/budget-view/{month}`; TUI does not

`shellout_core::db::load_budget_view_data` (`shellout-core/src/db/mod.rs:73-116`) exists primarily to serve the iOS budget-view endpoint. After iOS removal (Phase 1.5) the function survives in shellout-core but has zero callers. See D3 for whether to keep or remove.

### C9 — `serde` feature gate on shellout-core

`shellout-core/Cargo.toml:13-14` defines `serde = ["dep:serde", "dep:serde_json", "rust_decimal/serde-with-str"]`. Today the gate exists because the server enables it (`shellout-server/Cargo.toml:18 features = ["serde"]`) for HTTP JSON. The TUI also enables it (`shellout-tui/Cargo.toml:10 features = ["serde"]`) because `JsonTransaction::into_transaction()` is feature-gated and it's used by `import_transactions`.

Post-teardown only the TUI consumes shellout-core, and it always needs `serde`. The feature gate becomes dead optionality. See D5 for whether to drop it.

### C10 — TUI's `shellout-tui/src/db/` test-only mod

`mod db;` is `#[cfg(test)]`-gated at `main.rs:5-6` and the directory contains test-side wrappers that delegate to `shellout-core::db::*`. With the TUI owning the prod path through `SqliteRepository` → `shellout-core::db::*` directly, the test-only wrappers may become redundant. Default: leave alone unless they prove useless after Phase 3. Reassess Phase 4.

---

## List D — Uncertain (needs human judgment)

These cannot be decided by reading the code alone. Each one is a real fork that affects how Phases 3-4 proceed.

### D1 — Async vs blocking for the relocated Spiir client

- **Option A — Blocking (recommended).** The TUI is sync, no `tokio` runtime, the Spiir flow is a 3-request sequence with no concurrency. Rewrite to `reqwest::blocking::Client`. Already a TUI dep. Loses ~5 `.await`s; gains a simpler call from the Ctrl+S handler.
- **Option B — Keep async, add a tiny tokio runtime in the TUI.** Pulls in `tokio = { version = "1", features = ["rt"] }` as a TUI dep; the Ctrl+S handler does `tokio::runtime::Runtime::new()?.block_on(spiir::sync_spiir(...))`. Slightly more code, more deps, no benefit for a single sequential flow.

Recommendation: A.

### D2 — Fold or keep the `Repository` trait family

- **Option A — Keep (recommended).** `SqliteRepository` is the prod impl, `MockRepository` is the test impl. Handlers stay generic over `dyn Repository`. Same code, swap the impl.
- **Option B — Fold the abstraction.** Delete the traits, have handlers call `shellout-core::db::*` functions directly. Tests use in-memory SQLite via `tempfile`. Simpler. But: removes the mock injection point, larger diff, harder to roll back.

Recommendation: A through Phase 3, reassess in Phase 4. The "reuse first" tenet in CLAUDE.md suggests preserving the abstraction.

### D3 — Keep or remove `load_budget_view_data`

- **Option A — Remove (recommended).** Its only caller (`shellout-server::routes::budget_view`) dies in Phase 4. Removing it shrinks the API surface.
- **Option B — Keep and make the TUI use it.** The TUI currently loads transactions + computes the budget view in-process (via `App` state). Switching to `load_budget_view_data` for the budget view would centralize the computation but require refactoring the TUI's reload flow.

Recommendation: A. Don't refactor TUI loading mid-teardown; keep the load shape the TUI already has.

### D4 — Drop `BackgroundWriter`'s background-thread pattern entirely, or keep it for slow ops

- **Option A — Drop (recommended).** Local SQLite writes are sub-ms for the operations the TUI does. Synchronous repo calls are fine. Drop the worker thread, drop `pending` tracking, drop the error-drain pattern.
- **Option B — Keep background writes for slow ops.** Rename payee across thousands of transactions or full Spiir import could be slow enough to want backgrounding. But Spiir import already runs as an explicit user action with status display (B12); the only real candidate is bulk rename, which is also a single SQL UPDATE.

Recommendation: A. Reintroduce backgrounding only if a specific op proves slow.

### D5 — Drop `shellout-core`'s `serde` feature gate

- **Option A — Drop (recommended).** Make `serde`/`serde_json` hard deps. Removes `#[cfg(feature = "serde")]` from `JsonTransaction`/`import_transactions`/etc. Simpler. Cost: shellout-core gets two more deps even if a future consumer wouldn't want them.
- **Option B — Keep the gate.** Phase 4 just enables it from the TUI's Cargo.toml. Same as today.

Recommendation: A. The TUI is the only consumer; there's no second consumer to optimise for. Defer to your call if you want to keep the door open for future reuse of shellout-core in something non-serde.

### D6 — Persist Spiir credentials in the local config (already-there fields) vs prompt-each-time

- **Option A — Persist (recommended).** The `LocalConfig::spiir_username`/`spiir_password` fields already exist. Phase 3 reads them. UX matches today's server-side behaviour: credentials in config, no prompt.
- **Option B — Prompt every time.** More secure (no plaintext on disk) but more friction. Worth considering only if you want to harden the local-secret story as part of this work.

Recommendation: A. Don't expand scope mid-teardown. If hardening is worth doing, do it after.

### D7 — Should `sync_state` table survive?

The table is created at `schema.rs:171-177`. Its only documented uses (`shellout-core/src/sync.rs` device-id + seq, plus the server's `seed_db` clearing it) are pure demolition. **It looks like demolition,** but: any field that lives outside `settings` (which is the keeper-side KV) and falls into `sync_state` would be lost. `rg "sync_state"` shows only demolition-side reads/writes. Decision: demolition unless Phase 2 surfaces a non-sync read.

(Listed here as uncertain because it is so close to a silent-loss candidate that I want explicit acknowledgement before deletion.)

### D8 — `shellout-tui/src/sync/` directory naming

Rename to `import_status/` (or similar) for clarity in Phase 4, or leave the misleading name? Pure polish, no behaviour. Recommendation: rename if convenient, skip if it touches too many imports.

### D9 — Should the `app::AppConfig::writer: Option<BackgroundWriter>` field survive in any form?

App keeps a writer handle for the background-thread pattern. Without that pattern (D4 = A), the field disappears entirely along with the type. The 5+ test sites at `app/tests.rs:2055,2070,2098,2119,2171` (`app.writer = Some(BackgroundWriter::for_test(...))`) update accordingly: those tests assert reload-staleness behaviour that no longer exists. The tests themselves go with the seq-tracking demolition.

(Listed as uncertain because deleting tests should make you flinch — confirm before Phase 4.)

---

## Closing note

The keeper list above is intended to be conservative. If any item flagged "demolition" is actually serving an undocumented purpose, **list D is the right column to move it to**, not silently delete it.

Re-open this document if any phase surfaces something that should be a keeper but isn't on list B. The discipline only works if the list keeps up with discovery.
