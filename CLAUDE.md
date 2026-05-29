# Shellout

Personal finance transaction viewer and categorizer.

See [README.md](README.md) for architecture overview and setup. See [CONTRIBUTING.md](CONTRIBUTING.md) for development workflow and code style.

## Central tenet: REUSE FIRST

**This codebase will not accept duplicated logic.** Before adding a new component, action variant, or handler branch, find the closest existing one and embed/extend it. Concrete rules:

- **Lists of transactions**: embed `TransactionsView`. Build a `Vec<Transaction>` and `Vec<usize>` of identity indices, then `create_temp_state(&txs, &indices)` and call `view.render(frame, area, &state, focused)`. Pattern used by the budget category sidebar (`render_category_transactions` in `app/render.rs`) — copy that wiring.
- **Multi-select / visual mode**: `TransactionsView::enter_visual_mode / exit_visual_mode / is_visual_mode / selected_range` already exist. Do not reimplement.
- **Bulk transaction actions** (categorize, toggle approved, toggle next month): reuse `OpenCategoryPickerBulk`, `ToggleClearedBulk`, `ToggleNextMonthBulk`, `ApplyCategoryBulk`. They all route through `App::get_selected_all_indices()`. If a new context needs bulk actions, **extend `get_selected_all_indices()`** to detect that context — do not invent a parallel `*ForTransactions(Vec<usize>)` variant.
- **Popups/modals**: use `render_popup_frame(...)` for the chrome, render an existing component (e.g. `TransactionsView`) into the returned inner rect. Do not hand-roll a parallel `List` widget for transactions.
- **List navigation keys** (j/k, gg/G, Ctrl+d/u, zz, /): route through `handle_list_navigation_key` against a `ListNavigable`. Do not match `KeyCode::Char('j')` etc. inline.

If you find yourself writing logic that looks similar to logic elsewhere, stop and refactor for reuse before continuing.

## Quick Reference

```bash
cargo build --release          # Build
cargo test --workspace         # Run unit tests (TUI + shellout-core + shellout-server)
just check                     # Format + lint + test
just coverage                  # Generate coverage report
```

## Architecture

The project is a Cargo workspace with three members:
- `shellout-tui` -- TUI binary application (HTTP thin client, requires running shellout-server)
- `shellout-core` -- Shared library crate with budget calculations, DB operations, fuzzy matching, category suggestion, and recurring detection
- `shellout-server` -- HTTP REST API server (Axum) for data access, sync, and all storage

## Project Layout

```
shellout-core/    # Shared library (Rust)
  src/
    lib.rs          # Entry point, calculate_budget_for_month()
    models.rs       # Transaction, CategorySum, Recurrence, etc. (shared types)
    calculations.rs # Monthly totals, scheduled savings, category sums
    rollover.rs     # Per-category rollover across months
    month_utils.rs  # Month parsing, increment, decrement, months_between
    stats.rs        # Category statistics (averages, monthly data)
    db.rs           # All SQLite operations (reads + writes), sync changeset capture
    sync.rs         # Sync helpers: device ID, sequence tracking, changeset apply
    matching.rs     # Fuzzy matching (fuzzy_score, payee_similarity) using nucleo-matcher
    suggestion.rs   # Category suggestion scoring (payee, account, amount, recency)
    recurring.rs    # Recurring transaction detection and pattern matching
shellout-server/  # HTTP REST API server (Axum)
  src/
    main.rs         # CLI entry point (serve, init, seed subcommands)
    lib.rs          # Library entry point
    config.rs       # Environment-based configuration (SHELLOUT_DB_PATH, SHELLOUT_API_KEY, SHELLOUT_BIND)
    state.rs        # Shared application state (DB connection, config)
    auth.rs         # Bearer token authentication middleware
    error.rs        # API error types
    spiir.rs        # Server-side Spiir bank sync
    routes/
      mod.rs        # Route aggregation
      health.rs     # Health check endpoint
      sync.rs       # Sync endpoints: push, pull, baseline, spiir
      budget_view.rs # Budget view data endpoint
      transactions.rs # Transaction CRUD endpoints
      budgets.rs    # Budget CRUD endpoints
      categories.rs # Category management endpoints
      schedules.rs  # Schedule CRUD endpoints
      targets.rs    # Category target endpoints
      accounts.rs   # Account management endpoints
      settings.rs   # Settings endpoints
shellout-tui/     # TUI binary application (HTTP thin client)
  src/
    main.rs         # CLI entry point, loads config, creates HttpRepository, runs app
    config.rs       # Local TOML config (~/.config/shellout/config.toml)
    models.rs       # Re-exports from shellout-core + TUI-only types (JsonTransaction, Account)
    action.rs       # Action enum for state changes
    state.rs        # Application state
    filter.rs       # Inline filter state for list views
    input.rs        # Input handling utilities
    navigation.rs   # Navigation utilities (mouse, scroll)
    history.rs      # Navigation history (jumplist) for Ctrl+O/Ctrl+I
    picker.rs       # FuzzyPicker UI widget + re-exports fuzzy_score/payee_similarity from shellout-core
    suggestion.rs   # Re-exports CategorySuggester from shellout-core
    recurring.rs    # Re-exports RecurringDetector/RecurringSuggestion from shellout-core
    sync/           # Sync modules
      mod.rs        # Re-exports, module structure
      spiir.rs      # Spiir sync status display (relative time formatting)
    notification.rs # User-facing notifications (warnings/errors in footer)
    logging.rs      # File logging with tracing
    status.rs       # StatusMessage enum for footer feedback messages
    tui.rs          # Terminal setup/restore
    utils.rs        # Re-exports from shellout-core + TUI formatting/styles
    test_utils.rs   # Test utilities (test-only)
    proptests.rs    # Property-based tests (test-only)
    db/             # SQLite operations (test-only, gated behind #[cfg(test)])
      mod.rs        # init_db, get_db_path, delegations to shellout-core, tests
      accounts.rs   # Delegations to shellout-core for account operations
      budgets.rs    # Delegations to shellout-core for budget/category operations
      schedules.rs  # Delegations to shellout-core for schedule operations
      settings.rs   # TUI-only settings (panel sizes, sync config) + delegations for synced settings
      transactions.rs # Delegations to shellout-core + TUI-only import_transactions
    repository/     # Repository traits and implementations
      mod.rs        # Trait definitions (TransactionRepository, etc.)
      http.rs       # HTTP implementation calling shellout-server REST API
      sqlite.rs     # SQLite implementation for tests (test-only)
      mock.rs       # In-memory mock for testing (test-only)
    components/     # UI components
      mod.rs        # Component trait and exports
      account_panel.rs # Account selection panel
      transactions.rs  # Transaction list view
      schedule.rs   # Scheduled transactions view
      settings.rs   # Settings view
      footer.rs     # Footer component
      budget/       # Budget view (modular)
        mod.rs      # BudgetView, category sums, month navigation
        calculations.rs # Re-exports from shellout-core + TUI formatting/rendering helpers
        rollover.rs # Re-exports from shellout-core
    modals/         # Modal dialogs
      mod.rs        # Modal management
      category_picker.rs     # Category selection with fuzzy search
      budget_editor.rs       # Edit budget amounts
      bulk_budget_picker.rs  # Bulk budget assignment
      target_editor.rs       # Edit category targets
      schedule_editor.rs     # Edit scheduled transactions
      transaction_matcher.rs # Match transactions to schedules
      similar_transactions.rs # Similar transaction finder
      text_editor.rs         # Generic text editor modal
      confirm.rs             # Confirmation dialog
      help.rs                # Keybindings help
      scrollable_text.rs     # Scrollable text display
      category_delete_picker.rs # Category deletion with reassignment
    app/            # TUI application (modular structure)
      mod.rs        # App struct, state, main loop
      keys.rs       # Key binding definitions
      mouse.rs      # Mouse event handling
      render.rs     # UI rendering
      handlers/     # Action handlers (modular)
        mod.rs      # Handler dispatch
        budget.rs   # Budget-related actions
        category.rs # Category management actions
        navigation.rs # Navigation actions
        rename.rs   # Rename actions
        schedule.rs # Schedule actions
        search.rs   # Search/filter actions
    bin/
      spiir_probe.rs # Spiir API probe utility
ios/                # iOS companion app (SwiftUI, pure HTTP client)
  Package.swift     # SPM package definition (for tests)
  project.yml       # Xcode project generation config
  ShelloutBudget/
    ShelloutBudgetApp.swift   # App entry point
    ContentView.swift         # Root view (server connection setup)
    BudgetListView.swift      # Budget category list with month navigation, budget editing
    TransactionsView.swift    # Transaction list with search and filtering
    SyncedRootView.swift      # Tab view root after connection
    SyncService.swift         # HTTP client for shellout-server REST API
    Models.swift              # Data models with Codable (Transaction, CategorySum, BudgetViewData)
  ShelloutBudgetTests/
    ModelTests.swift            # Unit tests for data models
```

## Development Notes

A pure SwiftUI + HTTP thin client in the `ios/` directory. All data access and mutations go through `shellout-server`'s REST API — no local database, no Rust FFI.

- **Platform**: iOS 17+ / macOS 14+
- **Language**: Swift 5.10, SwiftUI
- **Data access**: All reads via `GET /api/v1/budget-view/{month}`, writes via REST endpoints
- **Build**: Run `xcodegen generate` in the `ios/` directory, then open `ios/ShelloutBudget.xcodeproj` in Xcode. No Rust toolchain required.
- **Budget editing**: Swipe left on a category to set/edit its budget via `PUT /api/v1/budgets/{category}/{month}`
- **Architecture**: `SyncService.swift` is an HTTP client wrapping the server API. Swift `Codable` models decode JSON responses (snake_case keys, string-encoded Decimals from `rust_decimal`).
- **Tests**: `swift test --package-path ios` (unit tests for data models)
- **Optimistic UI updates**: All mutations apply changes to local state immediately, fire HTTP in the background, and revert on failure. This is a core design principle — the UI must never block on network round-trips. Use `Transaction.withUserCategory()`, `Transaction.withCleared()`, `Transaction.withNextMonth()`, `CategorySum.withBudget()` to create modified copies. Connection errors show non-destructive alerts without replacing page content.
- **Multi-select**: Both `TransactionsView` and `CategoryTransactionsView` support edit mode with bulk Categorize/Approve/Unapprove actions. Bulk operations follow the same optimistic pattern.
- **Tap targets**: When using `Button` with `.buttonStyle(.plain)` in Lists/Forms, always add `.contentShape(Rectangle())` to the label so the entire row is tappable, not just the text/image subviews.
- **Boolean flags**: Use native SwiftUI `Toggle` for boolean fields in Forms — it's more idiomatic and provides full-row tap area automatically.

## Shellout Server

An HTTP REST API server in the `shellout-server/` directory that provides sync and data access for all clients.

- **Framework**: Axum with Tower middleware (CORS, tracing, auth)
- **Auth**: Bearer token (`SHELLOUT_API_KEY` environment variable)
- **Database**: Same SQLite schema as the TUI, configured via `SHELLOUT_DB_PATH`
- **Config**: Environment variables — `SHELLOUT_DB_PATH` (default `./shellout.db`), `SHELLOUT_API_KEY` (required), `SHELLOUT_BIND` (default `0.0.0.0:3000`)
- **CLI subcommands**: `serve` (start server), `init --db-path <path>` (create DB + generate API key), `seed --source <path>` (copy existing DB as server DB)

### Sync Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/v1/sync/push` | POST | Push a changeset from a client device |
| `/api/v1/sync/pull` | GET | Pull changesets since a given sequence number |
| `/api/v1/sync/baseline` | GET | Download a full database snapshot |
| `/api/v1/sync/spiir` | POST | Trigger server-side Spiir bank sync |

### Running the Server

```bash
cargo run -p shellout-server -- init --db-path ./shellout.db  # First-time setup
SHELLOUT_API_KEY=<key> SHELLOUT_DB_PATH=./shellout.db cargo run -p shellout-server  # Start
```

- Rust 2024 edition
- Uses ratatui for TUI, rusqlite for database
- Imports are idempotent (INSERT OR IGNORE on ID)
- Fuzzy search scores: prefix match > substring > character sequence
- Account panel shows accounts with most recent balance, supports filtering
- Archived accounts stored in `archived_accounts` table, shown in separate section
- Custom account order stored in `account_order` table
- **Always run `cargo fmt` before committing** to maintain consistent formatting
- **Table header alignment**: Align column headers with their content (right-align numeric columns like Amount/Balance/Budget, left-align text columns like Payee/Category/Date)
- **Never keep dead code around** - remove unused functions, methods, fields, and variants. Do not use `#[allow(dead_code)]` to suppress warnings.
- **Reuse existing utilities** - Before writing new calculation logic, check `shellout-tui/src/utils.rs` for existing functions like `calculate_category_stats` (12-month averages), `calculate_average`, `last_n_average`, etc. The budget editor and details panel already use these.

## Data Storage

- **Server database**: `~/Library/Application Support/shellout/transactions.db` (macOS, managed by shellout-server)
- **TUI config**: `~/.config/shellout/config.toml` (server URL, API key, panel sizes, Spiir credentials)
- Logs: `~/Library/Application Support/shellout/logs/shellout.log` (daily rolling)
- Schema: `transactions` table with `id`, `account_name`, `date`, `description` (displayed as "Payee"), `category_name`, `user_category`, `amount`, `balance`, `currency`, `cleared`, `next_month`, `notes`
- Original imported data preserved in `category_name`
- User edits stored separately in `user_category`
- `cleared` indicates transaction has been reviewed and approved (auto-set when category is assigned)
- The TUI has no local database -- all data is fetched from shellout-server via HTTP

## Key Bindings (TUI)

### Transaction View
| Key | Action |
|-----|--------|
| `j/k` | Navigate up/down (filters immediately in account panel) |
| `J/K` | Move account up/down in list (persisted) |
| `Ctrl+d/u` | Half-page down/up |
| `gg/G` | Home/End |
| `zz` | Center view on selected row |
| `/` or `-` | Open filter box (fuzzy match by payee/category/amount). Enter: apply filter and navigate list. Esc: clear filter |
| `s` | Find similar transactions (by payee) |
| `S` | Make recurring (create schedule from transaction) |
| `Ctrl+e` | Toggle account panel |
| `1/2/3/4` | Switch to Budget/Transactions/Schedule/Settings view |
| `Tab` | Switch focus between panels |
| `Ctrl+h/l` | Focus left/right panels |
| `Enter` | Select account/budget, or fold/unfold Archived header (in account panel) |
| `A` | Archive/unarchive account (in account panel) |
| `c` | Change category (opens picker with smart suggestions) |
| `r` | Rename payee (changes payee name across all matching transactions) |
| `Space` | Toggle approved status |
| `m` | Toggle next month budget |
| `e` | Edit note |
| `H` | Hide/show approved transactions |
| `u` | Undo last change |
| `Ctrl+r` | Redo last undone change |
| `Ctrl+o` | Jump back (navigation history) |
| `Ctrl+i` | Jump forward (navigation history) |
| `Ctrl+s` | Sync transactions from Spiir (requires credentials in Settings) |
| `Ctrl+Q` | Quit |
| `?` | Show keybindings help |
| `Esc` | Close panel/picker |
| `o` | Cycle sort column (Date -> Payee -> Category -> Amount -> Balance -> Account) |
| `O` | Toggle sort direction (ascending/descending) |

### Budget View
| Key | Action |
|-----|--------|
| `j/k` | Navigate up/down categories |
| `J/K` | Move category/header up/down in list (persisted) |
| `Ctrl+d/u` | Half-page down/up |
| `gg/G` | Home/End |
| `left/right` | Navigate left/right between months |
| `.` | Go to current month |
| `Space` | Toggle approved status for all transactions in selected category |
| `zz` | Center view on selected row |
| `/` | Open filter box (fuzzy search). Enter: apply filter and navigate list. Esc: clear filter |
| `b` | Set monthly budget for category |
| `B` | Bulk budget assignment (assign last month, average, or to assign for all categories) |
| `t` | Set savings target for category |
| `n` | Add new category at current position |
| `N` | Add new header at current position |
| `r` | Rename selected category or header |
| `x` | Delete selected header or category (with confirmation) |
| `I` | Toggle category ignored (greyed out, excluded from totals) |
| `O` | Toggle inflow category (marks category as source of "Ready to Assign" funds) |
| `Enter` | Fold/unfold header, or show category details panel |
| `h/l` or `Ctrl+h/l` | Focus left/right panels |
| `Ctrl+e` | Toggle account panel |
| `1/2/3/4` | Switch to Budget/Transactions/Schedule/Settings view |
| `Esc` | Close panel/unfocus details |
| `Ctrl+Q` | Quit |

### Category Details Panel (Budget View)
| Key | Action |
|-----|--------|
| `j/k` | Navigate up/down transactions |
| `v` | Toggle visual selection mode |
| `c` | Change category of selected transaction (bulk in visual mode) |
| `Space` | Toggle approved status (bulk in visual mode) |
| `m` | Toggle next month (bulk in visual mode) |
| `e` | Edit note |
| `S` | Make recurring (create schedule from transaction) |
| `Enter` | Navigate to transaction in account view |
| `h` | Return focus to budget categories |
| `Esc` | Exit visual mode, or return focus to budget categories |

### Schedule View
| Key | Action |
|-----|--------|
| `j/k` | Navigate up/down within current section |
| `Tab` | Switch between schedules and suggestions sections |
| `Ctrl+d/u` | Half-page down/up |
| `gg/G` | Home/End |
| `zz` | Center view on selected row |
| `/` | Open filter box (fuzzy search by payee/category). Enter: apply filter and navigate list. Esc: clear filter |
| `n` | Add new scheduled transaction |
| `e` | Edit selected schedule |
| `r` | Rename payee of selected schedule |
| `x` | Delete selected schedule (with confirmation) |
| `m` | Match transaction to schedule |
| `Enter` | Create schedule from suggestion (in suggestions section) |
| `I` | Ignore suggestion (in suggestions section) |
| `Ctrl+e` | Toggle account panel |
| `1/2/3/4` | Switch to Budget/Transactions/Schedule/Settings view |
| `o` | Cycle sort column (Next Date -> Payee -> Category -> Amount -> Recurrence) |
| `O` | Toggle sort direction (ascending/descending) |
| `Ctrl+Q` | Quit |

The schedule table shows a **Monthly Total** footer row that sums all scheduled transactions, accounting for their recurrence frequency (e.g., weekly transactions contribute ~4.33x their amount, yearly contribute 1/12).

### Settings View
| Key | Action |
|-----|--------|
| `Enter` | Edit selected setting |
| `x` | Clear setting value |
| `Esc` | Cancel editing |
| `Backspace` | Delete character (while editing) |
| `Ctrl+Q` | Quit |

## Import Format

Expects JSON array with PascalCase fields:
```json
[{"Id": "...", "Date": "...", "Description": "...", "Amount": -50.0, ...}]
```

IDs from JSON are used as primary keys. If missing, a deterministic hash is generated from date+amount+description+account.

## Budget View

- Select "Budget" from the account panel to view spending by category and month
- Shows all months with transaction data (past on left, future on right), centered on current month
- Categories display columns in this order: Budget, Activity, Obligations, Available
- Excludes archived accounts from calculations
- Categories sorted by net spending (highest first)
- A checkmark appears to the left of a category name when all transactions in that category for the selected month have been approved
- A checkmark appears to the left of a month name when all transactions in all categories for that month have been approved

### Column Definitions

| Column | Description | Color |
|--------|-------------|-------|
| **Budget** | Amount budgeted for this category this month | white |
| **Activity** | Net spending (Inflow - Outflow) | red < 0, white = 0, green > 0 |
| **Obligations** | Money reserved for scheduled transactions and targets | grey |
| **Available** | What you can freely spend (Balance - Obligations) | red < 0, white = 0, green > 0 |
| **Status** | Funding status indicator (red/yellow/green based on whether needs are covered) | varies |

### Key Concepts

**Available** is the most important number: it shows how much you can spend freely without dipping into money reserved for scheduled payments or targets. It is calculated as:
- Available = max(0, Balance - Obligations)
- Balance = Rollover + Activity + Budget

Rollover from previous months is included in the balance, but obligations are subtracted first. This means previous months' unspent funds roll into available, but only after covering any scheduled payments or savings targets.

**Obligations** shows the total amount reserved for:
- Scheduled transactions due this month (scheduled_due)
- Savings needed for future scheduled transactions (scheduled_savings_needed)
- Savings needed for targets (target_needed)

**Needed** shows how much you should budget this month:
- For scheduled_due: Rollover and net activity can cover immediate payments, so needed only includes the uncovered portion
- For savings obligations: These are shown in full because the catch-up calculation already accounts for accumulated savings (rollover + net). The savings rate adjusts based on progress - if you're behind, it increases; if you're ahead, it decreases.

**Key distinction**: Rollover represents money already saved toward future payments. The savings calculation uses this to compute a catch-up rate, but the "needed" amount shows what you should budget *this month* to stay on track - it's not reduced by rollover because that would double-count the accumulated savings.

### Inflow Categories (Ready to Assign)

Press `O` to mark a category as an inflow source. When marked:
- The category shows a down-arrow indicator next to its name
- The Budget, Obligations, and Available columns show `-` (not tracked)
- The status indicator uses Activity color (green/red/white)
- Only positive transactions (inflows) from this category count towards the "Inflow" stat in the header
- The category's balance rolls into the global rollover pool

This is similar to YNAB's "Ready to Assign" concept. Mark your income categories (e.g., "Salary", "Interest") as inflow sources so that only actual income counts as available funds to assign to other categories.

### Stats Line

The header shows aggregated totals for the selected month, split into left and right sections:

**Left side (inputs):**
- **Inflow**: Total income across all categories (green)
- **Overbudget**: Cumulative overbudget rolled over from previous months (red, only shown if > 0)
- **To Budget**: Amount available to assign this month = Inflow - Overbudget (colored green/red)
- **Budget**: Total budgeted amount (or "-" if no budgets set)

**Right side (status):**
- **Overspent**: Sum of negative Available values (red, only shown when non-zero)

**Buffer bar** (right-aligned, shown when terminal is wide enough):
- Cyan = Free buffer (net_worth - total_available)
- Yellow = Total available across categories
- Dark gray = Remaining to target
- Change number = budget forecast (inflow - total_budget)

### Bulk Budget Assignment

Press `B` to open the bulk budget assignment picker:
- **Assigned Last Month**: Copy all budget assignments from the previous month
- **Average Assigned**: Use the average of all historical budget assignments for each category
- **Needed**: Set each category's budget to its calculated "needed" amount
- **Activity**: Set each category's budget to offset its activity, bringing Available to zero

### Category Targets

Targets let you save toward a goal over time. Press `t` on a category to set:
- **Target Amount**: The amount to save (e.g., 1200)
- **Target Date**: When you want to reach the goal (YYYY-MM format)
- **Recurrence**: How often the target repeats

| Type | Monthly Obligation |
|------|-------------------|
| **One-time** | Amount / months remaining |
| **Monthly** | Full amount |
| **Every 2 months** | Amount / 2 |
| **Quarterly** | Amount / 3 |
| **Every 6 months** | Amount / 6 |
| **Yearly** | Amount / 12 |

### Status Indicator

A colored dot at the end of each category row showing funding status:
- **Red**: Total balance can't cover this month's scheduled payments (scheduled_due)
- **Yellow**: Can cover scheduled payments, but this month's budget + activity doesn't cover savings obligations
- **Green**: This month's contribution (budget + net activity) fully covers savings obligations

The status indicator checks whether you've *budgeted enough this month* to stay on track, not whether your total balance covers obligations.

### Category Details Panel

Press `Enter` on a category to open the details panel:
- **Stats**: Average spending over all time, 12 months, 6 months, and 3 months
- **Spending History**: Sparkline visualization of the last 12 months
- **Scheduled**: All scheduled transactions for this category
- **Target**: Progress towards goal (one-time) or recurrence pattern (recurring)
- **Obligations Breakdown**: Components of Obligations (scheduled due, scheduled savings, target savings)
- **Transactions**: List of transactions in this category for the selected month

When a **header** is selected, the panel shows aggregated statistics for all categories under that header.

## Category Suggestions

When pressing `c` to categorize a transaction, the picker shows smart suggestions:
- **Scoring factors**: Payee similarity (60%), account match (20%), amount similarity (10%), recency (10%)
- **Grey placeholder**: Shows the top suggestion when input is empty
- **Immediate accept**: Press Enter with empty input to accept the suggestion
- **Search reranking**: Typing filters and reranks suggestions (search term gets 3x weight)
- **Create new category**: When typing, a "+ Create: <text>" option appears at the bottom

The suggester uses fuzzy matching (nucleo-matcher) to find similar payees.

## Recurring Transaction Detection

The Schedule view automatically detects recurring transactions:
- Minimum 3 occurrences of the same payee within the past 12 months
- Supported patterns: Weekly, Bi-weekly, Monthly, Quarterly, Yearly
- Date tolerance: +/-2-15 days depending on interval
- Shows confidence score based on interval regularity, amount consistency, and recency

## Settings

### Budget Start Date

Sets a cutoff date for budget calculations. When configured:
- All transactions before this date are excluded from budget calculations
- Exception: transactions marked "next month" are included if their effective month is on or after the start date's month
- Transactions before the cutoff are displayed in grey
- Format: `YYYY-MM-DD`

## Testing

Unit tests cover core business logic (1157 tests across both crates):

**shellout-core** (181 tests):
- db.rs, matching.rs, suggestion.rs, recurring.rs, calculations.rs, rollover.rs, stats.rs, month_utils.rs, models.rs

**shellout (TUI)** (976 tests):
- picker.rs, components/budget/, components/settings.rs, sync/, notification.rs, app/, modals/, db/

Tests do not cover TUI rendering.

## Code Coverage

### Quick Start

```bash
# Install just (task runner)
cargo install just

# Run coverage (opens HTML report)
just coverage
```

### Coverage (cargo-llvm-cov)

Uses LLVM source-based instrumentation for accurate coverage. Runs on every push/PR via GitHub Actions.

```bash
just coverage           # HTML report, opens in browser
just coverage-summary   # Terminal summary
just coverage-check     # Verify 70% threshold
just coverage-lcov      # Generate lcov.info for CI
```

Or use scripts directly:
```bash
./scripts/coverage.sh --html
./scripts/coverage.sh --check
```

### CI Workflows

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| `ci.yml` | Push/PR | Formatting, linting, build, tests |
| `coverage.yml` | Push/PR | Coverage report + 70% threshold check |

### Critical Modules (for mutation testing)

- `shellout-core/src/calculations.rs` - Budget calculations
- `shellout-core/src/rollover.rs` - Rollover calculations
- `shellout-core/src/matching.rs` - Fuzzy matching
- `shellout-core/src/suggestion.rs` - Category suggestion scoring
- `shellout-core/src/recurring.rs` - Recurring transaction detection
- `shellout-core/src/db.rs` - All database write operations
- `shellout-tui/src/components/budget/mod.rs` - Budget view logic
- `shellout-tui/src/models.rs` - Data models
- `shellout-tui/src/utils.rs` - Utility functions
