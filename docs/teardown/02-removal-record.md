# Phase 4 — Removal Record

The final ledger of what was deleted during the teardown, by phase commit,
with a one-line justification each. Cross-references the Phase 1 list-A
entries that authorised the removal.

The columns: **Item** identifies what was removed; **List-A entry** points
back to `docs/teardown/01-keepers-and-demolition.md`; **Commit** is the
short SHA on `teardown/local-tui-only`; **Why** is the one-line reason.

## Phase 1.5 — iOS / Swift client

| Item | List-A entry | Commit | Why |
|---|---|---|---|
| `ios/` directory (Swift app + tests + xcodeproj + SPM package + xcodegen) | A: `ios/` | `020bc45` | No Swift client survives. Confirmed strict subset of HttpRepository — no iOS-only logic |
| `devenv.nix`: `languages.swift.enable`, `apple-sdk`, `xcodegen` | A: devenv Swift bits | `020bc45` | Inputs serving iOS development only |
| `justfile`: `ios-test` recipe | A: justfile iOS bits | `020bc45` | Ran `swift test --package-path ios`; no iOS to test |
| `.gitignore` iOS section (`**/xcuserdata/`, `ios/.build/`) | A | `020bc45` | iOS-specific patterns |
| `.dockerignore` `ios/` line | A | `020bc45` | iOS-specific exclusion |
| `CLAUDE.md`, `README.md`, `CONTRIBUTING.md` iOS sections | A: doc removals | `020bc45` | Drop iOS-only doc content; server/sync content left for Phase 4 |

## Phase 4a — shellout-server crate + deployment infrastructure

| Item | List-A entry | Commit | Why |
|---|---|---|---|
| `shellout-server/` (whole crate, ~5400 lines + 3807-line api_tests.rs) | A: whole crate | `7a646b0` | No client/server split survives; the TUI no longer talks HTTP. Domain coverage moved to shellout-core in Phase 2 |
| `Cargo.toml` workspace member `shellout-server` | A | `7a646b0` | Crate is gone |
| `Dockerfile`, `.dockerignore` | A: deployment artifacts | `7a646b0` | Multi-stage image of the server; no server to package |
| `k8s/` (all manifests + build-and-deploy.sh + secret templates) | A: k3s manifests | `7a646b0` | Single-replica k3s deployment of the server |
| `justfile`: `server`, `deploy*` recipes | A: justfile deploy bits | `7a646b0` | `cargo run -p shellout-server` and `k8s/build-and-deploy.sh` wrappers |

## Phase 4b — TUI swap to local + BackgroundWriter + HttpRepository

| Item | List-A entry | Commit | Why |
|---|---|---|---|
| `shellout-tui/src/repository/http.rs` (`HttpRepository`, 566 lines) | A: TUI HTTP-coupled | `c0bc673` | Sole release-build `Repository` impl was HTTP; replaced by `SqliteRepository` |
| `shellout-tui/src/write_queue.rs::BackgroundWriter` + `WriteError` + `ReloadData` + `ReloadOutcome` + `parse_latest_seq` + HTTP `execute_write` | A: HTTP write/reload thread machinery (D4 = drop) | `c0bc673` | Writes are now synchronous local SQLite; no thread / seq tracking needed |
| `shellout-tui/src/app/mod.rs` — `writer`, `reload_rx`, `last_reload_etag`, `last_server_poll` fields + `drain_write_errors`, `trigger_background_reload`, `latest_acked_seq`, `reload_is_safe`, `check_reload_complete`, `apply_reload` methods | C5 (entanglement) | `c0bc673` | Background reload + seq-staleness guard existed only for the HTTP race; gone with the writer |
| `prompt_server_config` + `ensure_server_config` in `main.rs` | A: server-prompt | `c0bc673` | No server to prompt for |
| `LocalConfig::server_url`, `LocalConfig::server_api_key`, `LocalConfig::server_config()` | A: server-config | `c0bc673` | Same |
| `SettingsRepository::load_server_config` + `save_server_setting` trait methods | A | `c0bc673` | Replaced by `load_spiir_credentials` / `save_spiir_credentials` |
| `SettingKey::ServerUrl` / `SettingKey::ServerApiKey` | A | `c0bc673` | Replaced by `SpiirUsername` / `SpiirPassword` |
| `Action::SaveServerSetting(String, Option<String>)` | A | `c0bc673` | Replaced by `Action::SaveSpiirCredential(SpiirCredentialField, Option<String>)` |
| `BudgetView::update_targets` (dead method) | — | `c0bc673` | Sole caller was `apply_reload`; deleted with it |
| `ScheduleView::refresh` + its test (dead method) | — | `c0bc673` | Sole caller was `apply_reload`; deleted with it |
| `WriteOp::display_name` | — | `c0bc673` | Sole caller was `drain_write_errors`; deleted with it |
| `db/settings.rs::{load_panel_sizes, save_panel_sizes, load_server_config, save_server_setting, save_last_sync}` | A: db/settings dead fns | `c0bc673` | TUI-local settings now stored exclusively in TOML via `LocalConfig` |
| 7 reload-guard + apply_reload tests + 2 BackgroundWriter `for_test` tests in `app/tests.rs` | D9 (explicit ack) | `c0bc673` | Tested behaviour that no longer exists |
| Cargo deps: `percent-encoding`, dev-deps `base64`, `getrandom` | A | `c0bc673` | Used only by `HttpRepository` for URL encoding and auth-key generation |

## Phase 4c — shellout-core sync + feature gates

| Item | List-A entry | Commit | Why |
|---|---|---|---|
| `shellout-core/src/sync.rs` (`load_or_create_device_id`, `load_next_seq`, `save_next_seq`, `save_device_id`, `ensure_sync_state_table`, `apply_changeset`, `uuid_v4`) | A: shellout-core sync | `64be6ba` | Device identity, seq tracking, and changeset apply — multi-device sync substrate |
| `shellout-core/src/sync/tests.rs` (8 tests) | A | `64be6ba` | Tested the deleted sync code |
| `shellout-core/src/db/sync.rs` (`capture_changeset`, `latest_changeset_seq`) | A | `64be6ba` | SQLite session-API substrate for changeset capture; only the server used it |
| `shellout-core/src/db/schema.rs` — `changeset_log` and `sync_state` `CREATE TABLE` statements | A: sync tables | `64be6ba` | The append-only WAL and device-id KV; sync-only (D7 ack) |
| `shellout-core/src/db/mod.rs::SYNCED_TABLES` constant | A: SYNCED_TABLES | `64be6ba` | Listed the 13 tables attached to a SQLite session; capture is gone |
| `shellout-core/src/db/mod.rs::load_budget_view_data` + `BudgetViewData` | A: load_budget_view_data (D3 = remove) | `64be6ba` | Sole caller was the iOS budget-view endpoint, gone with the server |
| `rusqlite` `session` feature in workspace `Cargo.toml` | A | `64be6ba` | Only used by `capture_changeset`/`apply_changeset` |
| `shellout-core/Cargo.toml` `serde` feature flag (D5 = drop) | D5 | `64be6ba` | TUI is sole consumer and always wanted it; the gate added complexity for no consumer |
| All `#[cfg(feature = "serde")]` / `#[cfg_attr(feature = "serde", derive(...))]` attributes across shellout-core | D5 | `64be6ba` | Made unconditional; derives are now always-on |

## Phase 4d — doc updates + this record

| Item | List-A entry | Commit | Why |
|---|---|---|---|
| `CLAUDE.md`: Architecture, Project Layout, Shellout Server, Sync Endpoints, Running the Server, Data Storage (server-DB wording), Testing counts, mutation.yml workflow row | A: CLAUDE.md doc updates | (this commit) | Replaced with local-first descriptions; project layout reflects the actual 2-crate workspace |
| `README.md`: Architecture diagram, three-crate table, Running (server start), Spiir Sync (server-side), Shellout Server, Docker, Data Storage (server DB), CI mutation.yml row, `just mutants` recipe | A: README doc updates | (this commit) | Same, plus drops a Docker section that documented the deleted Dockerfile |
| `CONTRIBUTING.md`: three-crate Project Structure, `shellout-server/src/` layout, `just server` recipe, Swift toolchain in setup notes, Mutation Testing section, `just mutants-diff` reference, "HTTP and mock implementations" in repository pattern note | A | (this commit) | Reflects 2-crate workspace, local DB, no mutation-testing recipes in justfile |

## Items intentionally retained

These were considered for removal during teardown but kept for the reasons noted.

| Item | Status | Why kept |
|---|---|---|
| `WriteOp` enum + `execute_write_via_repo` (`write_queue.rs`) | Kept | The handlers across the TUI dispatch through `App::enqueue_write(WriteOp::Foo)`. Collapsing every call site to `repo.foo(...)` would touch ~25 handler files for no behaviour change. The enum is now just a dispatch shape; the HTTP/thread/seq machinery around it is gone |
| `shellout-tui/src/sync/` (status display: `SyncState`, `SyncStatus`, `format_relative_time`) | Kept | Despite the name, it's the Spiir-import status display (Idle / Syncing / Success / Error) shown in the footer. Still relevant after teardown. D8 left renaming optional |
| `Repository` trait family (`shellout-tui/src/repository/mod.rs`) | Kept (D2 = A) | `SqliteRepository` is the prod impl; `MockRepository` is the test impl. Handlers stay generic over `dyn Repository` |
| `shellout-tui/src/db/` thin wrappers | Kept | Test fixture convenience; the `init_db` and `get_candidate_transactions` wrappers are `#[cfg(test)]` post-teardown but the budget/account/schedule wrappers carry production logic |
| `shellout-core/src/db/tests.rs::test_load_budget_view_data_integration` | Kept (renamed in spirit) | Despite the name, it tests the composition of loaders + `calculate_budget_for_month` rather than the deleted function. The composition is still keeper code |
| 3 `extract_csrf_token` tests | Kept | Spiir keeper; characterization tests survive into `shellout-tui/src/spiir/tests.rs` |

## Final ledger

Per commit, lines changed (across the workspace) on top of `main`:

```
f64cc18 docs(teardown): phase 0 — current-state map                     +333  -0
1d3e618 docs(teardown): phase 1 — keepers, demolition, entanglements    +368  -0
020bc45 teardown(phase 1.5): remove Swift/iOS client                    +5    -7413
870ee9a chore: address pre-existing clippy lints from Rust 1.95 bump    +28   -45
0820b2b chore: remove unused ListNavigator and adjust_list_offset       +0    -198
266572d teardown(phase 2): characterization tests                       +1159 -0
02160f8 teardown(phase 3): extract Spiir client to shellout-tui         +398  -7
7a646b0 teardown(phase 4a): delete shellout-server + deployment infra   +1    -6482
c0bc673 teardown(phase 4b): switch TUI to local SQLite, drop ...        +348  -2020
64be6ba teardown(phase 4c): delete shellout-core sync + serde gate      +27   -571
```

Final architecture is the target architecture from the original brief: one
local Rust TUI binary owning a local SQLite database, with one-way idempotent
import from Spiir. No server, no Swift client, no sync, no multi-device
machinery.
