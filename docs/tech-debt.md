# Tech Debt Register

Living record of identified technical debt, scored and prioritized. Created
after the local-first teardown (see `docs/teardown/`). Scoring:
**Priority = (Impact + Risk) × (6 − Effort)**, each 1–5.

## Resolved

| # | Item | Type | Commit |
|---|------|------|--------|
| 1 | CI toolchain unpinned → clippy lint drift broke CI on unrelated PRs | Infra | phase A — `dtolnay/rust-toolchain@1.91.1` in all CI jobs |
| 2 | `load_budget_view_data`/`BudgetViewData` dead code | Code | already removed in teardown; phase A renamed the orphaned test + comment |
| 3 | Test schema hand-maintained, drifting from `schema.rs` (missing `reconciled`) | Test | phase B — `setup_test_db` now calls the real `init_db` |
| 4 | Stale doc refs (`scripts/coverage.sh`, `just coverage-summary`, mutation-testing labels) | Docs | phase A |
| 6 | `sync/` module misnamed (no sync exists) | Code | phase B — renamed to `import_status/`; `SyncState`/`SyncStatus` → `ImportState`/`ImportStatus` |

## Deferred (investigated, intentionally not done)

### #5 — Collapse TUI `db/` wrapper layer · Priority 9

`shellout-tui/src/db/*.rs` (~348 LOC) are pure error-mapping passthroughs to
`shellout-core::db` (the `?` in `Ok(core::db::foo()?)` already converts
`DbError` → `color_eyre::Report`). Consumed by exactly two non-test sites:
`SqliteRepository` and a test `init_db` import.

**Why deferred:** the layer carries **75 tests** across `db/tests.rs`,
`db/budgets/tests.rs`, `db/schedules/tests.rs`. A significant share exercise
`shellout-core` *write* paths that `shellout-core`'s own 242-test suite does
not fully cover — category-target CRUD, inflow/hidden/ignored set CRUD,
schedule save/match/ignore writes, recurrence round-tripping. Collapsing the
layer safely therefore means **relocating ~75 tests into `shellout-core`**
(with name-collision dedup against the existing suite) plus rewriting ~40
`SqliteRepository` methods — a ~600-line, multi-file refactor. Deleting the
tests outright would be silent coverage loss. The payoff is removing a single
error-mapping indirection hop. Not worth it as standalone work; do it only
when already restructuring that area, and do it as a **relocation**, never a
deletion.

### #7 — Inline the `WriteOp` enum · Priority 6

Post-teardown, `write_queue.rs` is a tagged union dispatched immediately by
`execute_write_via_repo` to repo methods (the background-writer/seq machinery
it once justified is gone). Inlining it would replace the enum + dispatch with
a closure-based `write()` helper across ~30 handler call sites.

**Why deferred:** on inspection this is arguably a *clarity regression*, not a
fix — `WriteOp` is a clean, inspectable, testable command representation, and
scattering it into ~30 closures trades that seam away for churn with zero
behaviour change. Leave as-is unless a concrete need (e.g. reintroducing async
writes) changes the calculus.

## Acceptable-as-is (noted, not debt)

- **Settings split storage**: machine-local settings (panel sizes, Spiir
  credentials, `last_sync`) live in TOML config; data-portable settings
  (`budget_start_date`, `buffer_target`) live in the SQLite `settings` table.
  Intentional and documented in `repository/sqlite.rs` — keep.
