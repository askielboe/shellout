# Shellout

Personal finance transaction viewer and categorizer.

## Quick Reference

```bash
cargo build --release          # Build
./target/release/shellout      # Run TUI (view transactions)
./target/release/shellout import <file.json>  # Import transactions
cargo test --workspace         # Run unit tests (TUI + shellout-core + shellout-server)
just coverage                  # Generate coverage report
just mutants                   # Run mutation testing
just ios-ffi                   # Build shellout-core for iOS + generate Swift bindings
```

## Architecture

The project is a Cargo workspace with three members:
- `shellout-tui` — TUI binary application
- `shellout-core` — Shared library crate with budget calculations, all write operations, fuzzy matching, category suggestion, and recurring detection, exposed to iOS via UniFFI
- `shellout-server` — HTTP REST API server (Axum) for sync and data access

```
shellout-core/    # Shared library (Rust + UniFFI for iOS FFI)
  src/
    lib.rs          # Entry point, UniFFI scaffolding, calculate_budget_for_month()
    models.rs       # Transaction, CategorySum, Recurrence, etc. (shared types)
    calculations.rs # Monthly totals, scheduled savings, category sums
    rollover.rs     # Per-category rollover across months
    month_utils.rs  # Month parsing, increment, decrement, months_between
    stats.rs        # Category statistics (averages, monthly data)
    db.rs           # All SQLite operations (reads + writes), sync changeset capture, UniFFI exports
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
shellout-tui/     # TUI binary application
src/
  main.rs         # CLI entry point, argument parsing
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
    manager.rs    # SyncManager - changeset capture, HTTP push/pull to server
  notification.rs # User-facing notifications (warnings/errors in footer)
  logging.rs      # File logging with tracing
  status.rs       # StatusMessage enum for footer feedback messages
  tui.rs          # Terminal setup/restore
  utils.rs        # Re-exports from shellout-core + TUI formatting/styles
  test_utils.rs   # Test utilities (test-only)
  proptests.rs    # Property-based tests (test-only)
  db/             # SQLite operations (modular structure)
    mod.rs        # init_db, get_db_path, delegations to shellout-core, tests
    helpers.rs    # Private helpers (decimal conversion)
    accounts.rs   # Delegations to shellout-core for account operations
    budgets.rs    # Delegations to shellout-core for budget/category operations
    schedules.rs  # Delegations to shellout-core for schedule operations
    settings.rs   # TUI-only settings (panel sizes, sync config) + delegations for synced settings
    transactions.rs # Delegations to shellout-core + TUI-only import_transactions
  repository/     # Repository traits and implementations
    mod.rs        # Trait definitions (TransactionRepository, etc.)
    sqlite.rs     # SQLite implementation delegating to db/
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
ios/                # iOS companion app (SwiftUI)
  Package.swift     # SPM package definition (for tests)
  project.yml       # Xcode project generation config
  Generated/        # UniFFI-generated Swift bindings (gitignored, run just ios-ffi)
  ShelloutCore.xcframework  # Compiled Rust library for iOS (gitignored)
  ShelloutBudget/
    ShelloutBudgetApp.swift   # App entry point
    ContentView.swift         # Root view (server connection setup, baseline download)
    BudgetListView.swift      # Budget category list with month navigation, budget editing
    CoreBridge.swift          # Bridge between local Swift types and Rust FFI
    SyncService.swift         # HTTP sync: push changesets to server, pull from server
    Models.swift              # Data models (Transaction, CategorySum, etc.)
  ShelloutBudgetTests/
    ModelTests.swift            # Unit tests for data models
scripts/
  build-ios.sh      # Cross-compile shellout-core for iOS + generate Swift bindings
```

## iOS Companion App (ShelloutBudget)

A SwiftUI companion app in the `ios/` directory that displays and edits budget data from the same SQLite database used by the TUI.

- **Platform**: iOS 17+ / macOS 14+
- **Language**: Swift 5.10, SwiftUI
- **Database access**: Downloads baseline database from server on first launch
- **Build**: Run `just ios-ffi` first, then open `ios/ShelloutBudget.xcodeproj` in Xcode
- **FFI**: Budget calculations, all write operations, fuzzy matching, category suggestion, and recurring detection use the shared Rust library (`shellout-core`) via UniFFI. `CoreBridge.swift` converts between local Swift types and FFI types.
- **Budget editing**: Swipe left on a category to set/edit its budget. Changesets pushed to server via HTTP.
- **Sync**: Bidirectional via HTTP push/pull to `shellout-server`. `SyncService.swift` manages device identity, polling for server changesets, and applying them. Each device has a unique `deviceId` stored in `sync_state`.
- **Tests**: `swift test --package-path ios` (unit tests for data models)
- **Key pattern**: All core logic (budget calculations, write operations, fuzzy matching, category suggestion, recurring detection) lives in `shellout-core` (Rust), shared between TUI and iOS via UniFFI. Only one implementation to maintain.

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

## Data Storage

- Database: `~/Library/Application Support/shellout/transactions.db` (macOS)
- Logs: `~/Library/Application Support/shellout/logs/shellout.log` (daily rolling)
- Schema: `transactions` table with `id`, `account_name`, `date`, `description` (displayed as "Payee"), `category_name`, `user_category`, `amount`, `balance`, `currency`, `cleared`, `next_month`
- Original imported data preserved in `category_name`
- User edits stored separately in `user_category`
- `cleared` indicates transaction has been reviewed and approved (auto-set when category is assigned)
- `sync_state` table stores device ID and sequence numbers for HTTP sync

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
| `Space` | Toggle approved status (✓) |
| `m` | Toggle next month budget (→) |
| `H` | Hide/show approved transactions |
| `u` | Undo last change |
| `Ctrl+r` | Redo last undone change |
| `Ctrl+o` | Jump back (navigation history) |
| `Ctrl+i` | Jump forward (navigation history) |
| `Ctrl+s` | Sync transactions from Spiir (requires credentials in Settings) |
| `Ctrl+Q` | Quit |
| `?` | Show keybindings help |
| `Esc` | Close panel/picker |
| `o` | Cycle sort column (Date → Payee → Category → Amount → Balance → Account) |
| `O` | Toggle sort direction (ascending/descending) |

### Budget View
| Key | Action |
|-----|--------|
| `j/k` | Navigate up/down categories |
| `J/K` | Move category/header up/down in list (persisted) |
| `Ctrl+d/u` | Half-page down/up |
| `gg/G` | Home/End |
| `←/→` | Navigate left/right between months |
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
| `o` | Cycle sort column (Next Date → Payee → Category → Amount → Recurrence) |
| `O` | Toggle sort direction (ascending/descending) |
| `Ctrl+Q` | Quit |

The schedule table shows a **Monthly Total** footer row that sums all scheduled transactions, accounting for their recurrence frequency (e.g., weekly transactions contribute ~4.33× their amount, yearly contribute 1/12).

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

## Development Notes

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
- **Reuse existing utilities** - Before writing new calculation logic, check `src/utils.rs` for existing functions like `calculate_category_stats` (12-month averages), `calculate_average`, `last_n_average`, etc. The budget editor and details panel already use these.

## Budget View

- Select "Budget" from the account panel to view spending by category and month
- Shows all months with transaction data (past on left, future on right), centered on current month
- Categories display columns in this order: Budget, Activity, Obligations, Available
- Excludes archived accounts from calculations
- Categories sorted by net spending (highest first)
- A checkmark (✓) appears to the left of a category name when all transactions in that category for the selected month have been approved
- A checkmark (✓) appears to the left of a month name when all transactions in all categories for that month have been approved

### Column Definitions

| Column | Description | Color |
|--------|-------------|-------|
| **Budget** | Amount budgeted for this category this month | white |
| **Activity** | Net spending (Inflow - Outflow) | red < 0, white = 0, green > 0 |
| **Obligations** | Money reserved for scheduled transactions and targets | grey |
| **Available** | What you can freely spend (Balance - Obligations) | red < 0, white = 0, green > 0 |
| **Status ●** | Funding status indicator (red/yellow/green based on whether needs are covered) | varies |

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

This design helps you know exactly what you can sustainably spend, given your fixed commitments and flexible goals.

### Inflow Categories (Ready to Assign)

Press `O` to mark a category as an inflow source. When marked:
- The category shows a `↓` indicator next to its name
- The Budget, Obligations, and Available columns show `-` (not tracked)
- The status indicator (●) uses Activity color (green/red/white)
- Only positive transactions (inflows) from this category count towards the "Inflow" stat in the header
- The category's balance rolls into the global rollover pool

This is similar to YNAB's "Ready to Assign" concept. Mark your income categories (e.g., "Salary", "Interest") as inflow sources so that only actual income counts as available funds to assign to other categories.

### Stats Line

The header shows aggregated totals for the selected month, split into left and right sections:

**Left side (inputs):**
- **Inflow**: Total income across all categories (green)
- **Overbudget**: Cumulative overbudget rolled over from previous months (red, only shown if > 0)
  - When you budget more than your inflow in a month, the excess carries forward
  - This debt reduces your "To Budget" amount until paid off by future surplus
- **To Budget**: Amount available to assign this month = Inflow - Overbudget (colored green/red)
- **Budget**: Total budgeted amount (or "-" if no budgets set)
  - Shows ⚠ warning (yellow) when overbudgeted this month (Budget > To Budget)
  - Overbudget amount shown in red: `(+123.45)`

**Right side (status):**
- **Overspent**: Sum of negative Available values (red, only shown when non-zero)

**Buffer bar** (right-aligned, shown when terminal is wide enough):
```
Buffer: [██████▓▓▓▓░░░░░░░░░░░░░░░░░░░░] +1200
         cyan  yellow  dark gray
```
- **Cyan** = Free buffer (`net_worth - total_available`) — money not available in any budget category
- **Yellow** = Total available across categories — budgeted, unspent, not reserved for obligations
- **Dark gray** = Remaining to target
- Change number = budget forecast (`inflow - total_budget`): positive means money left to assign (green), negative means overbudgeted / depleting buffer (red)
- Net worth is adjusted for `next_month` flags: transactions flagged as next month have their amounts subtracted from the month they're dated in, since they belong to the next month's budget

### Budget

Press `b` on a category to set a monthly budget. The budget amount affects the "Available" column. Budgets are month-specific.

### Bulk Budget Assignment

Press `B` to open the bulk budget assignment picker. This allows you to quickly set budgets for all categories at once for the current month:

- **Assigned Last Month**: Copy all budget assignments from the previous month
- **Average Assigned**: Use the average of all historical budget assignments for each category
- **Needed**: Set each category's budget to its calculated "needed" amount (covers this month's savings obligations plus any uncovered scheduled payments)
- **Activity**: Set each category's budget to offset its activity, bringing Available to zero

Use number keys `1-4` for quick selection or `j/k` to navigate and `Enter` to confirm.

### Category Targets

Targets let you save toward a goal over time. Press `t` on a category to set:
- **Target Amount**: The amount to save (e.g., 1200)
- **Target Date**: When you want to reach the goal (YYYY-MM format) - required for one-time targets, optional for recurring
- **Recurrence**: How often the target repeats (use ↑/↓ or j/k to cycle)

**Target Types:**

| Type | Description | Monthly Obligation |
|------|-------------|-------------------|
| **One-time** | Save toward a specific date | Amount ÷ months remaining |
| **Monthly** | Save this amount every month | Full amount |
| **Every 2 months** | Save this amount every 2 months | Amount ÷ 2 |
| **Quarterly** | Save this amount every quarter | Amount ÷ 3 |
| **Every 6 months** | Save this amount every 6 months | Amount ÷ 6 |
| **Yearly** | Save this amount every year | Amount ÷ 12 |

For recurring targets, you can optionally set an end date. After that date, the target will no longer contribute to obligations.

To delete a target, open the editor and clear the amount field (or set to 0), then press Enter.

### Status Indicator

A colored dot (●) appears at the end of each category row showing the funding status:
- **Red**: Total balance can't cover this month's scheduled payments (scheduled_due)
- **Yellow**: Can cover scheduled payments, but this month's budget + activity doesn't cover savings obligations
- **Green**: This month's contribution (budget + net activity) fully covers savings obligations

**Important**: The status indicator checks whether you've *budgeted enough this month* to stay on track, not whether your total balance covers obligations. This prevents the misleading situation where rollover from previous months makes the status appear green even when you haven't budgeted anything for the current month.

Example: If you have a yearly $1200 payment and need to save $100/month:
- Month 1: Budget $100 → Green (you budgeted what's needed)
- Month 2 without budgeting: Yellow (rollover exists, but you haven't budgeted this month's $100)
- Month 2 with $100 budget: Green (you budgeted this month's contribution)

### Category Details Panel

Press `Enter` on a category to open the details panel on the right. The panel shows:

- **Stats**: Average spending over all time, 12 months, 6 months, and 3 months
- **Spending History**: Sparkline visualization of the last 12 months
- **Scheduled**: All scheduled transactions for this category, sorted by date. Future months' dates are shown in magenta.
- **Target**: For one-time targets, shows progress towards the goal with a visual progress bar. For recurring targets, shows the recurrence pattern and monthly equivalent amount.
- **Obligations Breakdown**: Shows the components of Obligations (scheduled due, scheduled savings, target savings)
- **Transactions**: List of transactions in this category for the selected month (includes transactions dated in this month that were moved to next month's budget)

When a **header** is selected (instead of a category), the panel shows aggregated statistics for all categories under that header:
- Stats and sparkline are aggregated across all categories in the header
- Scheduled transactions from all categories are combined
- Obligations breakdown shows the sum across all categories
- Instead of transactions, a list of categories is shown with their activity and available amounts

## Status Indicators

- ` ` (blank): Unapproved transaction
- `✓`: Approved - transaction has been reviewed and categorized
- `→`: Next month - counts in following month's budget

## Category Suggestions

When pressing `c` to categorize a transaction, the picker shows smart suggestions based on historical data:

- **Scoring factors**: Payee similarity (60%), account match (20%), amount similarity (10%), recency (10%)
- **Grey placeholder**: Shows the top suggestion when input is empty
- **Immediate accept**: Press Enter with empty input to accept the suggestion
- **Search reranking**: Typing filters and reranks suggestions (search term gets 3x weight)
- **Create new category**: When typing, a "+ Create: <text>" option appears at the bottom of the list. Navigate down to select it and press Enter to create a new category with your search term.

The suggester uses fuzzy matching (nucleo-matcher) to find similar payees, making it effective even when payee names vary slightly (e.g., "NETTO STORE 123" matches "Netto").

## Similar Transactions

Press `s` in the Transaction View to find transactions with similar payees to the selected one. The similar transactions modal shows:
- Transactions ranked by payee similarity score
- Status indicators (approved, next month)
- Date, amount, payee, and category for each transaction

From the modal, you can:
- Navigate with `j/k`
- Change category with `c`
- Toggle approved with `Space`
- Toggle next month with `m`
- Jump to the transaction with `Enter`

This is useful for bulk categorization of similar transactions (e.g., all transactions from "NETTO").

## Recurring Transaction Detection

The Schedule view automatically detects recurring transactions from your history and shows them as suggestions. Detection criteria:
- Minimum 3 occurrences of the same payee within the past 12 months
- Supported patterns: Weekly, Bi-weekly, Monthly, Quarterly, Yearly
- Date tolerance: ±2-15 days depending on interval
- Shows confidence score based on interval regularity, amount consistency, and recency

Suggestions appear in a separate section below scheduled transactions. Use `j/k` to navigate between sections, `Enter` to create a schedule from a suggestion, or `I` to ignore it. Ignored suggestions are shown at the bottom under an "Ignored" header with grey styling.

## Settings

Select "Settings" from the account panel (below Schedule) to configure application settings.

### Budget Start Date

Sets a cutoff date for budget calculations. When configured:
- All transactions before this date are excluded from budget calculations (monthly totals, rollovers, category averages)
- Exception: transactions marked "next month" are included if their effective month is on or after the start date's month
- Transactions before the cutoff are displayed in grey in transaction views
- Format: `YYYY-MM-DD` (e.g., `2025-01-01`)

This is useful when:
- Starting fresh with budgeting from a specific date
- Ignoring historical data that doesn't reflect current spending patterns
- Migrating from another budgeting system

To clear the setting, press `x` or edit and submit an empty value.

### Spiir Sync

Shellout can sync transactions directly from [Spiir](https://spiir.dk), a Nordic bank aggregation service. Configure in Settings:

- **Spiir Username**: Your Spiir login email
- **Spiir Password**: Your Spiir password (stored in plain text in the database)

Once configured, press `Ctrl+S` from any view to sync. The footer shows sync status:
- `⠋ Syncing...` (animated spinner) - Sync in progress
- `● 5m ago` (green dot) - Last sync successful, with relative timestamp
- `● Sync failed` (red dot) - Sync error

The sync process:
1. Logs into mine.spiir.dk via HTTP (no browser required)
2. Downloads all transactions as JSON
3. Imports new transactions into the database (existing transactions are skipped)

## Testing

Unit tests cover core business logic (1157 tests across both crates):

**shellout-core** (181 tests):
- **db.rs**: SQLite read/write operations, sync changeset capture, SYNCED_TABLES
- **matching.rs**: Fuzzy matching algorithm, payee similarity scoring
- **suggestion.rs**: Category suggestion scoring, payee matching, reranking with search
- **recurring.rs**: Recurring transaction detection, pattern matching, fuzzy payee grouping
- **calculations.rs**, **rollover.rs**, **stats.rs**, **month_utils.rs**, **models.rs**: Budget calculations, rollovers, statistics

**shellout (TUI)** (976 tests):
- **picker.rs**: FuzzyPicker UI widget, filter behavior, navigation
- **components/budget/**: Month extraction, category sums calculation, budget view navigation, rollover, archived account filtering
- **components/settings.rs**: Date validation, editing state management
- **sync/spiir.rs**: CSRF token extraction, relative time formatting, sync state management
- **sync/manager.rs**: Session capture, HTTP push/pull, changeset round-trip (insert/update/delete)
- **notification.rs**: Notification levels, TTL, queue management, expiration
- **app/**: Category panel navigation, transaction selection
- **modals/**: Input handling, navigation, and action dispatch for all modal dialogs
- **db/**: Integration tests for delegated operations (budget, schedule, account, category CRUD)

Tests do not cover TUI rendering.

## Code Coverage & Mutation Testing

### Quick Start

```bash
# Install just (task runner)
cargo install just

# Install coverage and mutation tools
just setup

# Run coverage (opens HTML report)
just coverage

# Run mutation testing on critical modules
just mutants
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

### Mutation Testing (cargo-mutants)

Verifies test quality by injecting bugs and checking if tests catch them. More valuable than coverage for finding weak tests.

```bash
just mutants            # Critical modules (~30 min)
just mutants-diff       # Recent changes only
just mutants-file src/components/budget/mod.rs  # Specific file
just mutants-full       # Full codebase (hours)
```

**CI Schedule:**
- **PRs**: Runs on changes to critical files (scoped to diff)
- **Weekly**: Full critical module testing (Sunday midnight UTC)
- **Manual**: Trigger via GitHub Actions for full or diff testing

### CI Workflows

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| `ci.yml` | Push/PR | Formatting, linting, build, tests |
| `coverage.yml` | Push/PR | Coverage report + 70% threshold check |
| `mutation.yml` | Weekly/PR/Manual | Mutation testing for test quality |

### Critical Modules

These modules have the most important business logic and are prioritized for mutation testing:

- `shellout-core/src/calculations.rs` - Budget calculations
- `shellout-core/src/rollover.rs` - Rollover calculations
- `shellout-core/src/matching.rs` - Fuzzy matching
- `shellout-core/src/suggestion.rs` - Category suggestion scoring
- `shellout-core/src/recurring.rs` - Recurring transaction detection
- `shellout-core/src/db.rs` - All database write operations
- `src/components/budget/mod.rs` - Budget view logic
- `src/models.rs` - Data models
- `src/utils.rs` - Utility functions
