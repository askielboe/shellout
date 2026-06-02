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
cargo test --workspace         # Run unit tests
just check                     # Format + lint + test
just coverage                  # Generate coverage report
```

## Architecture

Local-first: a single Rust TUI binary that owns the SQLite database as its
source of truth. One-way idempotent import pulls transactions from the Synci
bank-aggregation REST API into the local DB. No server, no other clients, no
sync. See `docs/architecture.md` for the canonical doc.

The project is a Cargo workspace with two members:
- `shellout-tui` — TUI binary application (ratatui), opens the local SQLite DB
- `shellout-core` — Shared library: budget calculations, all SQLite read/write
  operations, fuzzy matching, category suggestion, recurring detection,
  domain models

## Project Layout

```
shellout-core/    # Shared library (Rust)
  src/
    lib.rs          # Entry point, calculate_budget_for_month()
    models.rs       # Transaction, CategorySum, Recurrence, JsonTransaction, etc.
    calculations.rs # Monthly totals, scheduled savings, category sums
    rollover.rs     # Per-category rollover across months
    month_utils.rs  # Month parsing, increment, decrement, months_between
    stats.rs        # Category statistics (averages, monthly data)
    matching.rs     # Fuzzy matching (fuzzy_score, payee_similarity)
    suggestion.rs   # Category suggestion scoring
    recurring.rs    # Recurring transaction detection
    db/
      mod.rs        # open_readonly/open_readwrite, helpers, DbError
      schema.rs     # init_db: idempotent CREATE TABLE / ALTER TABLE
      reads.rs      # load_* functions
      writes.rs     # save_*, import_transactions (INSERT OR IGNORE dedup)
shellout-tui/     # TUI binary application
  src/
    main.rs         # CLI entry point: import / synci-fetch / view subcommands
    config.rs       # ~/.config/shellout/config.toml (db_path, panel sizes, Synci token, import cutover, account excludes, last_sync)
    synci/          # Blocking Synci REST client (bearer token → paged fetch → JSON)
    models.rs       # Re-exports from shellout-core
    action.rs       # Action enum for state changes
    state.rs        # Application state
    filter.rs       # Inline filter state for list views
    input.rs        # Input handling utilities
    navigation.rs   # Navigation utilities (mouse, scroll)
    history.rs      # Navigation history (jumplist) for Ctrl+O/Ctrl+I
    picker.rs       # FuzzyPicker UI widget
    import_status/  # Synci-import status display (Idle/Syncing/Success/Error)
    notification.rs # User-facing notifications (warnings/errors in footer)
    logging.rs      # File logging with tracing
    status.rs       # StatusMessage enum for footer feedback messages
    tui.rs          # Terminal setup/restore
    utils.rs        # TUI formatting/styles + shellout-core re-exports
    write_queue.rs  # WriteOp enum + execute_write_via_repo (synchronous dispatch)
    test_utils.rs   # Test utilities (test-only)
    proptests.rs    # Property-based tests (test-only)
    db/             # Thin shellout-core wrappers (color_eyre error mapping)
      mod.rs        # rename_category
      accounts.rs   # account ops
      budgets.rs    # budget/category ops
      schedules.rs  # schedule ops
      settings.rs   # buffer_target, budget_start_date, folded_headers
      transactions.rs
    repository/     # Repository abstraction
      mod.rs        # Trait definitions
      sqlite.rs     # SqliteRepository (production impl, against the local DB)
      mock.rs       # In-memory mock for testing (test-only)
    components/     # UI components
      mod.rs        # Component trait and exports
      account_panel.rs # Account selection panel
      transactions.rs  # Transaction list view
      schedule.rs   # Scheduled transactions view
      settings.rs   # Settings view (BudgetStartDate, BufferTarget, SynciToken)
      footer.rs     # Footer component
      budget/       # Budget view (modular)
        mod.rs      # BudgetView, category sums, month navigation
        calculations.rs
        rollover.rs
    modals/         # Modal dialogs (CategoryPicker, BudgetEditor, BulkBudgetPicker, etc.)
    app/            # TUI application
      mod.rs        # App struct, state, main loop, trigger_sync (Synci fetch),
                    #   poll_sync (local import + balances + reload), enqueue_write
      keys.rs       # Key binding definitions
      mouse.rs      # Mouse event handling
      render.rs     # UI rendering
      suggestions.rs # Background category-suggestion worker (off-thread scoring)
      handlers/     # Action handlers (budget, category, navigation, rename, schedule, search)
```

## Data Storage

- **Local database**: `~/Library/Application Support/shellout/transactions.db`
  (macOS). Override with `db_path` in the config file.
- **TUI config**: `~/.config/shellout/config.toml`
  (`db_path`, panel sizes, Synci token, `synci_import_after` cutover, `synci_exclude_accounts`, `last_sync`).
- **Logs**: `~/Library/Application Support/shellout/logs/shellout.log` (daily rolling).
- **Schema**: `transactions` table with `id`, `account_name`, `date`,
  `description` (displayed as "Payee"), `category_name`, `user_category`,
  `amount`, `currency`, `cleared`, `next_month`, `notes`. Per-account current
  balances live in a separate `account_balances` table (the Synci anchor for
  net-worth calculations).
- Original imported data preserved in `category_name`. User edits stored
  separately in `user_category`. `cleared` indicates the transaction has been
  reviewed and approved (auto-set when a category is assigned).

## Conventions

- Rust 2024 edition.
- Uses ratatui for the TUI, rusqlite for the database.
- Imports are idempotent (`INSERT OR IGNORE` on `transactions.id`; missing IDs
  get a deterministic `gen_<hex>` hash from date+amount+description+account).
- Fuzzy search scores: prefix match > substring > character sequence.
- Account panel shows accounts with most recent balance, supports filtering.
- Archived accounts stored in `archived_accounts` table, shown in separate section.
- Custom account order stored in `account_order` table.
- **Always run `cargo fmt` before committing** to maintain consistent formatting.
- **Table header alignment**: align column headers with their content
  (right-align numeric columns, left-align text columns).
- **Never keep dead code around** — remove unused functions, methods, fields,
  and variants. Do not use `#[allow(dead_code)]` to suppress warnings.
- **Reuse existing utilities** — Before writing new calculation logic, check
  `shellout-tui/src/utils.rs` for existing functions like
  `calculate_category_stats`, `calculate_average`, `last_n_average`.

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
| `Ctrl+1/2/3/4` | Switch to Budget/Transactions/Schedule/Settings view |
| `Tab` | Switch focus between panels |
| `Ctrl+h/l` | Focus left/right panels |
| `Enter` | Select account/budget, or fold/unfold Archived header (in account panel) |
| `A` | Archive/unarchive account (in account panel) |
| `c` | Change category (opens picker with smart suggestions); advances the cursor to the next uncategorized row |
| `1/2/3` | Approve inline suggestion #1/#2/#3 for the selected uncategorized transaction; advances the cursor to the next uncategorized row |
| `r` | Rename payee (changes payee name across all matching transactions) |
| `Space` | Toggle approved status; when approving (unchecked → checked), advances the cursor to the next unchecked row |
| `m` | Toggle next month budget |
| `e` | Edit note |
| `H` | Hide/show approved transactions |
| `u` | Undo last change (reverts both the data change and the cursor advance, refocusing the affected row) |
| `Ctrl+r` | Redo last undone change |
| `Ctrl+o` | Jump back (navigation history) |
| `Ctrl+i` | Jump forward (navigation history) |
| `Ctrl+s` | Sync transactions from Synci (requires token in Settings) |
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
| `Ctrl+1/2/3/4` | Switch to Budget/Transactions/Schedule/Settings view |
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
| `Ctrl+1/2/3/4` | Switch to Budget/Transactions/Schedule/Settings view |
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
- **Inline in the transaction list**: every uncategorized row shows its single best guess as dim "ghost" text in the Category column (`Groceries·`, with a trailing `·` marking it as an un-applied guess), so you can triage the whole list at a glance. The *selected* uncategorized row's full top-3 appear in the footer as `Suggest  [1] Groceries  [2] Dining  [3] Household   · c: more` (cyan rank brackets, grey names). Press `1`/`2`/`3` to approve suggestion #1/#2/#3 on the selected row without opening the picker (same apply path — sets the category and approves it). Categorizing (`c`/`1`/`2`/`3`) advances the cursor to the next uncategorized row, and approving with `Space` advances to the next unchecked row, so you can clear a backlog without reaching for `j`; `u`/undo reverts both the data change and that cursor advance, refocusing the affected row. The top-N cap (3, named `MAX_SUGGESTIONS` in `app/suggestions.rs`) is the single contract shared by the ghost, footer hint, and approve keys. Scoring a row against the full history is O(history), so it runs on a **background worker thread** (`app/suggestions.rs`), never in `render`: the main loop requests suggestions for all *visible* uncategorized rows (bounded by the viewport), the worker computes them against a transaction snapshot, and results are drained into the view cache each iteration and filled in gracefully. The ghost, footer, and `1/2/3` handler all read the same cache, so display and action can never diverge. The snapshot refreshes on reload and after category/payee edits (via `write_queue::affects_suggestions`) so in-session categorizations are learned.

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

Unit tests cover core business logic across both crates (~1170 tests).

**shellout-core**: db (reads, writes, schema, dedup), matching, suggestion,
recurring, calculations, rollover, stats, month_utils, models.

**shellout-tui**: picker, components/budget/, components/settings,
import_status, notification, app, modals, db (thin wrappers), synci (REST
client + balance reconstruction via tiny_http mock).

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
just coverage-check     # Verify 70% threshold
just coverage-lcov      # Generate lcov.info for CI
```

### CI Workflows

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| `ci.yml` | Push/PR | Formatting, linting, build, tests |

### Critical Modules (prioritize test coverage here)

- `shellout-core/src/calculations.rs` — budget calculations
- `shellout-core/src/rollover.rs` — rollover calculations
- `shellout-core/src/matching.rs` — fuzzy matching
- `shellout-core/src/suggestion.rs` — category suggestion scoring
- `shellout-core/src/recurring.rs` — recurring transaction detection
- `shellout-core/src/db/writes.rs` — all DB write operations (incl. dedup)
- `shellout-core/src/models.rs` — domain models (incl. `JsonTransaction` hash)
- `shellout-tui/src/components/budget/mod.rs` — budget view logic
- `shellout-tui/src/synci/mod.rs` — Synci REST client (fetch + account balances)
- `shellout-tui/src/utils.rs` — utility functions
