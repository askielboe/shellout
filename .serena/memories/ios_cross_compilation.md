# iOS Cross-Compilation Notes

## buildtime_bindgen + session

`libsqlite3-sys`'s `session` feature implicitly depends on `buildtime_bindgen`.
This means any crate using `rusqlite` with `features = ["bundled", "session"]`
will trigger bindgen during build.

Cross-compiling for iOS requires `BINDGEN_EXTRA_CLANG_ARGS` in `scripts/build-ios.sh`:

```bash
# Device
BINDGEN_EXTRA_CLANG_ARGS="--sysroot=$IOS_SDK -target aarch64-apple-ios"

# Simulator
BINDGEN_EXTRA_CLANG_ARGS="--sysroot=$SIM_SDK -target aarch64-apple-ios-simulator"
```

Without this, bindgen fails with "could not run bindgen on header sqlite3/sqlite3.h".

## Adding write operations (pattern)

1. Add raw SQL function to `shellout-core/src/db.rs` (e.g. `save_budget`)
2. Wrap with `with_sync()` for session-based changeset capture
3. Export via `#[uniffi::export]` function taking `db_path: String, sync_dir: Option<String>`
4. Add Swift bridge in `CoreBridge.swift`
5. TUI delegates to shellout-core: `shellout_core::db::foo(conn, ...).map_err(|e| eyre::eyre!("{e}"))`

## Sync gotchas

- `with_sync()` must `CREATE TABLE IF NOT EXISTS sync_state` before using it — iOS baseline DB may lack it
- Never use `try?` for FFI calls in Swift — use `do/catch` and surface errors
- TUI polls iCloud changesets every 30s via `poll_icloud_sync()` in `App::run()` (stored as `Option<Arc<SyncManager>>` on `App`)
