# Shellout

Personal finance transaction viewer and categorizer.

## Quick Reference

```bash
cargo build --release          # Build
./target/release/shellout      # Run TUI (view transactions)
./target/release/shellout import <file.json>  # Import transactions
cargo test                     # Run unit tests
```

## Architecture

```
src/
  main.rs       # CLI entry point, argument parsing
  models.rs     # Transaction, JsonTransaction, Account structs
  db.rs         # SQLite operations (init, import, load, update)
  picker.rs     # CategoryPicker with fuzzy search
  suggestion.rs # Category suggestion scoring (payee, account, amount, recency)
  recurring.rs  # Recurring transaction detection and pattern matching
  budget.rs     # BudgetView, category sums, month calculations
  settings.rs   # SettingsView, budget start date configuration
  history.rs    # Navigation history (jumplist) for Ctrl+O/Ctrl+I
  sync.rs       # Spiir sync - HTTP login, transaction download
  app.rs        # TUI App, rendering, event handling, account panel
```

## Data Storage

- Database: `~/Library/Application Support/shellout/transactions.db` (macOS)
- Schema: `transactions` table with `id`, `account_name`, `date`, `description` (displayed as "Payee"), `category_name`, `user_category`, `amount`, `balance`, `currency`, `cleared`, `reconciled`
- Original imported data preserved in `category_name`
- User edits stored separately in `user_category`
- `cleared` indicates transaction verified against bank statement
- `reconciled` indicates transaction is locked after reconciliation

## Key Bindings (TUI)

### Transaction View
| Key | Action |
|-----|--------|
| `j/k` | Navigate up/down (filters immediately in account panel) |
| `J/K` | Move account up/down in list (persisted) |
| `Ctrl+d/u` | Half-page down/up |
| `gg/G` | Home/End |
| `zz` | Center view on selected row |
| `/` or `-` | Search transactions (fuzzy search by payee/category/amount) |
| `s` | Find similar transactions (by payee) |
| `S` | Make recurring (create schedule from transaction) |
| `Ctrl+e` | Toggle account panel |
| `Ctrl+1/2/3/4` | Switch to Budget/Transactions/Schedule/Settings view |
| `Tab` | Switch focus between panels |
| `h/l` | Focus left/right panels |
| `Enter` | Select account/budget, or fold/unfold Archived header (in account panel) |
| `a` | Archive/unarchive account (in account panel) |
| `c` | Change category (opens picker with smart suggestions) |
| `r` | Rename payee (changes payee name across all matching transactions) |
| `Space` | Toggle cleared status (✓) |
| `m` | Toggle next month budget (→) |
| `H` | Hide/show cleared transactions |
| `R` | Start reconciliation for current account |
| `u` | Undo last change |
| `Ctrl+r` | Redo last undone change |
| `Ctrl+o` | Jump back (navigation history) |
| `Ctrl+i` | Jump forward (navigation history) |
| `Ctrl+s` | Sync transactions from Spiir (requires credentials in Settings) |
| `q` | Quit |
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
| `zz` | Center view on selected row |
| `/` | Search categories (fuzzy search) |
| `b` | Set monthly budget for category |
| `B` | Bulk budget assignment (assign last month, average, or to assign for all categories) |
| `t` | Set savings target for category |
| `n` | Add new category at current position |
| `N` | Add new header at current position |
| `r` | Rename selected category or header |
| `x` | Delete selected header or category (with confirmation) |
| `I` | Toggle category ignored (greyed out, excluded from totals) |
| `O` | Toggle category rollover (when disabled, balance rolls into global Rollover) |
| `Enter` | Fold/unfold header, or show category details panel |
| `h/l` | Focus left/right panels |
| `Ctrl+e` | Toggle account panel |
| `Ctrl+1/2/3/4` | Switch to Budget/Transactions/Schedule/Settings view |
| `Esc` | Close panel/unfocus details |
| `q` | Quit |

### Category Details Panel (Budget View)
| Key | Action |
|-----|--------|
| `j/k` | Navigate up/down transactions |
| `v` | Toggle visual selection mode |
| `c` | Change category of selected transaction (bulk in visual mode) |
| `Space` | Toggle cleared status (bulk in visual mode) |
| `m` | Toggle next month (bulk in visual mode) |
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
| `n` | Add new scheduled transaction |
| `e` | Edit selected schedule |
| `r` | Rename payee of selected schedule |
| `x` | Delete selected schedule (with confirmation) |
| `m` | Match transaction to schedule |
| `Enter` | Create schedule from suggestion (in suggestions section) |
| `I` | Ignore suggestion (in suggestions section) |
| `Ctrl+e` | Toggle account panel |
| `Ctrl+1/2/3/4` | Switch to Budget/Transactions/Schedule/Settings view |
| `o` | Cycle sort column (Next Date → Payee → Category → Amount → Recurrence) |
| `O` | Toggle sort direction (ascending/descending) |
| `q` | Quit |

The schedule table shows a **Monthly Total** footer row that sums all scheduled transactions, accounting for their recurrence frequency (e.g., weekly transactions contribute ~4.33× their amount, yearly contribute 1/12).

### Settings View
| Key | Action |
|-----|--------|
| `Enter` | Edit selected setting |
| `x` | Clear setting value |
| `Esc` | Cancel editing |
| `Backspace` | Delete character (while editing) |
| `q` | Quit |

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

## Budget View

- Select "Budget" from the account panel to view spending by category and month
- Shows all months with transaction data (past on left, future on right), centered on current month
- Categories display columns in this order: Rollover, Inflow, Outflow, Net, Needed, Budget, Balance
- Excludes archived accounts from calculations
- Categories sorted by net spending (highest first)
- A checkmark (✓) appears to the left of a category name when all transactions in that category for the selected month have been cleared or reconciled
- A checkmark (✓) appears to the left of a month name when all transactions in all categories for that month have been cleared or reconciled

### Column Definitions

| Column | Description |
|--------|-------------|
| **Rollover** | Balance carried forward from all previous months |
| **Inflow** | Sum of all income for that category for the month (green) |
| **Outflow** | Sum of all expenses for that category for the month (red) |
| **Net** | Inflow minus Outflow |
| **Needed** | Amount needed to meet scheduled payments or targets (does not change when budgeting) |
| **Budget** | Amount budgeted for this category this month |
| **Balance** | Rollover + Net + Budget (total available after this month's activity plus budget) |
| **Status ●** | Funding status indicator (red/yellow/green based on whether needs are covered) |

### Rollover

The "Rollover" column shows the cumulative balance carried forward from all prior months. It is calculated by accumulating each month's balance (Net + Budget) over time. Positive rollovers are shown in green.

**Important**: Negative balances do not roll forward to individual categories. Instead, when a category's cumulative balance goes negative, the rollover resets to zero and the negative amount is absorbed into a global "Overspent" pool. This prevents categories from accumulating debt while ensuring the overall budget remains balanced.

**Per-category rollover toggle**: Press `O` to disable rollover for a category. When disabled:
- The category shows a `Ø` indicator next to its name
- The Rollover, Needed, Budget, and Balance columns show `-` (not tracked)
- The status indicator (●) uses Net color (green/red/grey)
- Its inflow/outflow still count in totals, but rollover/budget/needed/balance are excluded

This is useful for categories where you don't want to track accumulated savings (e.g., monthly bills).

### Stats Line

The header shows aggregated totals for the selected month (same values as the totals row at the bottom):
- **Status dot (●)**: Overall budget health indicator using the same logic as individual categories:
  - Red: Balance is negative or can't cover scheduled payments
  - Yellow: Can cover scheduled payments but not all targets/future needs
  - Green: Fully funded (balance covers all needs)
  - Blue: Overfunded (balance exceeds needs)
- **Rollover**: Sum of rollover balances from all non-ignored categories (excludes rollover-disabled)
- **Inflow**: Total income across all categories
- **Outflow**: Total expenses across all categories
- **Net**: Inflow - Outflow
- **Needed**: Sum of needed amounts across all categories
- **Budget**: Total budgeted amount (or "-" if no budgets set)
- **Balance**: Sum of balance across all categories

### Budget

Press `b` on a category to set a monthly budget. The "Balance" column shows `Net + Budget`. Budgets are month-specific.

### Bulk Budget Assignment

Press `B` to open the bulk budget assignment picker. This allows you to quickly set budgets for all categories at once for the current month:

- **Assigned Last Month**: Copy all budget assignments from the previous month
- **Average Assigned**: Use the average of all historical budget assignments for each category
- **Needed**: Set each category's budget to its "Needed" amount (covering the month's deficit)
- **Net**: Set each category's budget to the negative of its net value, zeroing out the balance

Use number keys `1-4` for quick selection or `j/k` to navigate and `Enter` to confirm.

### Category Targets

Targets let you save toward a goal over time. Press `t` on a category to set:
- **Target Amount**: The total amount you want to save (e.g., 1200)
- **Target Date**: When you want to reach the goal (YYYY-MM format)

To delete a target, open the editor and clear the amount field (or set to 0), then press Enter.

### Needed Column

The "Needed" column shows how much you need to budget to meet scheduled payments and targets. It considers:
- **Scheduled transactions**: Payments due this month
- **Scheduled savings**: Future scheduled payments requiring monthly savings
- **Targets**: Explicit savings targets with deadlines

The calculation is `(required - Net).max(0)` where `required` is the maximum of scheduled_due, scheduled_savings_needed, and target_needed. This means Needed shows either your spending deficit (if Net is negative) or your unmet requirements, whichever is greater. Unlike Balance, Needed does not change when you budget money.

### Budget Column

The "Budget" column shows the amount budgeted for this category this month.

### Balance Column

The "Balance" column shows the total available funds for a category after this month's activity and budget assignment. It is calculated as `Rollover + Net + Budget`.

Color coding:
- Green: Positive balance
- Red: Negative balance
- Grey: Zero balance

### Status Indicator

A colored dot (●) appears at the end of each category row showing the funding status:
- **Red**: Can't cover this month's scheduled payments (balance < 0 or balance < scheduled_due)
- **Yellow**: Can cover scheduled payments but not targets/future needs
- **Green**: Fully funded (balance >= all needs including targets)

### Category Details Panel

Press `Enter` on a category to open the details panel on the right. The panel shows:

- **Stats**: Average spending over all time, 12 months, 6 months, and 3 months
- **Spending History**: Sparkline visualization of the last 12 months
- **Next Scheduled**: The next upcoming scheduled transaction for this category (date, amount, description)
- **Target**: Progress towards any savings target with a visual progress bar showing percentage complete
- **Needed Breakdown**: Shows the components of the Needed calculation (Net, Scheduled, Target, and resulting Needed value)
- **Transactions**: List of transactions in this category for the selected month

## Reconciliation

Reconciliation allows you to verify your transactions match your bank statement:

1. Mark individual transactions as "cleared" using `Space` (shows ✓)
2. When ready, press `R` to open the reconciliation dialog
3. Enter your bank statement balance
4. If the statement balance matches the sum of reconciled + cleared transactions, press Enter to lock all cleared transactions as "reconciled" (shows 🔒)
5. Reconciled transactions cannot be cleared/uncleared

Status indicators:
- ` ` (blank): Uncleared transaction
- `✓`: Cleared - verified against bank statement
- `🔒`: Reconciled - permanently locked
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
- Status indicators (cleared, reconciled, next month)
- Date, amount, payee, and category for each transaction

From the modal, you can:
- Navigate with `j/k`
- Change category with `c`
- Toggle cleared with `Space`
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

Unit tests cover core business logic (677 tests):

- **models.rs**: Transaction display logic, JSON conversion, ID generation, field defaults
- **picker.rs**: Fuzzy matching algorithm, scoring logic, filter behavior, navigation
- **suggestion.rs**: Category suggestion scoring, payee matching, reranking with search
- **budget.rs**: Month extraction, category sums calculation, budget view navigation, archived account filtering
- **recurring.rs**: Recurring transaction detection, pattern matching, fuzzy payee grouping
- **settings.rs**: Date validation, editing state management
- **sync.rs**: CSRF token extraction, relative time formatting, sync state management
- **app/**: Category panel navigation, transaction selection
- **modals/**: Input handling, navigation, and action dispatch for all modal dialogs

Tests do not cover TUI rendering or database operations.
