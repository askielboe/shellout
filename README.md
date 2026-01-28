# Shellout

A terminal-based personal finance application for viewing, categorizing, and budgeting transactions. Inspired by [YNAB](https://www.ynab.com/), Shellout helps you track spending, assign budgets, and understand where your money goes—all from the command line.

## Features

- **Transaction Management**: Import, view, and categorize transactions with fuzzy search
- **Zero-Based Budgeting**: Assign every dollar a job with monthly budgets per category
- **Savings Targets**: Set goals with target amounts and dates, track progress over time
- **Scheduled Transactions**: Track recurring payments, auto-detect patterns from history
- **Smart Suggestions**: AI-powered category suggestions based on payee, account, and spending patterns
- **Spiir Integration**: Sync transactions directly from Nordic banks via Spiir
- **Multiple Accounts**: Manage and filter by accounts, archive unused ones

## Screenshots

*Coming soon*

## Prerequisites

- **Rust 1.85+** (required for Rust 2024 edition)
- **SQLite** (bundled with the application)

### Installing Rust

If you don't have Rust installed:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Verify you have Rust 1.85 or later:

```bash
rustc --version
# Should show: rustc 1.85.0 or higher
```

If you have an older version, update with:

```bash
rustup update stable
```

## Installation

```bash
git clone https://github.com/yourusername/shellout.git
cd shellout
cargo build --release
```

The binary will be at `./target/release/shellout`.

Optionally, copy it to your PATH:

```bash
cp ./target/release/shellout ~/.local/bin/
# or
sudo cp ./target/release/shellout /usr/local/bin/
```

## Quick Start

### 1. Import Your Transactions

Export transactions from your bank as JSON and import them:

```bash
shellout import transactions.json
```

Expected JSON format:

```json
[
  {
    "Id": "unique-id",
    "Date": "2025-01-15",
    "Description": "Grocery Store",
    "Amount": -50.00,
    "Balance": 1000.00,
    "Currency": "USD",
    "Account": "Checking"
  }
]
```

Fields:
- `Id` (optional): Unique identifier. If missing, a hash is generated from date+amount+description+account
- `Date`: Transaction date (YYYY-MM-DD)
- `Description`: Payee name
- `Amount`: Negative for expenses, positive for income
- `Balance` (optional): Account balance after transaction
- `Currency` (optional): Currency code
- `Account` (optional): Account name

### 2. Launch the TUI

```bash
shellout
```

### 3. Categorize Transactions

1. Navigate to a transaction with `j/k`
2. Press `c` to open the category picker
3. Type to filter categories or accept the smart suggestion
4. Press `Enter` to confirm

### 4. Set Up Your Budget

1. Press `1` to switch to Budget view
2. Navigate to a category with `j/k`
3. Press `b` to set a monthly budget
4. Press `t` to set a savings target (optional)

### 5. Review and Approve

1. Review each transaction in the Transaction view
2. Press `Space` to mark transactions as approved (✓)
3. Use `H` to hide approved transactions and focus on unreviewed ones

## Key Bindings

### Global

| Key | Action |
|-----|--------|
| `1/2/3/4` | Switch views: Budget/Transactions/Schedule/Settings |
| `Ctrl+e` | Toggle account panel |
| `Tab` | Switch focus between panels |
| `Ctrl+h/l` | Focus left/right panel |
| `Ctrl+Q` | Quit |
| `?` | Show keybindings help |

### Navigation (All Views)

| Key | Action |
|-----|--------|
| `j/k` | Move down/up |
| `Ctrl+d/u` | Half-page down/up |
| `gg/G` | Go to top/bottom |
| `zz` | Center view on selection |
| `/` | Search (fuzzy) |

### Transaction View

| Key | Action |
|-----|--------|
| `c` | Change category |
| `r` | Rename payee |
| `Space` | Toggle approved status (✓) |
| `m` | Toggle next month (→) |
| `H` | Hide/show approved transactions |
| `s` | Find similar transactions |
| `S` | Create schedule from transaction |
| `J/K` | Move account up/down in list |
| `u` | Undo |
| `Ctrl+r` | Redo |
| `Ctrl+o/Ctrl+i` | Jump back/forward (navigation history) |
| `o/O` | Cycle sort column / Toggle sort direction |

### Budget View

| Key | Action |
|-----|--------|
| `h/l` or `←/→` | Navigate months |
| `.` | Go to current month |
| `b` | Set monthly budget |
| `B` | Bulk budget assignment |
| `t` | Set savings target |
| `n/N` | Add new category/header |
| `r` | Rename category or header |
| `x` | Delete category or header |
| `J/K` | Reorder categories |
| `I` | Toggle category ignored |
| `O` | Toggle inflow category |
| `Enter` | Show category details / Fold header |
| `Space` | Toggle approved for all transactions in category |

### Category Details Panel

| Key | Action |
|-----|--------|
| `j/k` | Navigate transactions |
| `v` | Visual selection mode |
| `c` | Change category (bulk in visual mode) |
| `Space/m` | Toggle approved/next month |
| `Enter` | Jump to transaction |
| `h/Esc` | Return to budget categories |

### Schedule View

| Key | Action |
|-----|--------|
| `n` | Add new schedule |
| `e` | Edit schedule |
| `r` | Rename payee |
| `x` | Delete schedule |
| `m` | Match transaction to schedule |
| `Tab` | Switch between schedules/suggestions |
| `Enter` | Create schedule from suggestion |
| `I` | Ignore suggestion |

### Settings View

| Key | Action |
|-----|--------|
| `Enter` | Edit setting |
| `x` | Clear setting |
| `Backspace` | Delete character while editing |

## Budget Concepts

### Zero-Based Budgeting

Every dollar gets assigned a job. The Budget view shows four columns per category:

| Column | Description |
|--------|-------------|
| **Budget** | Amount budgeted for this category this month |
| **Activity** | Actual spending (negative) or income (positive) |
| **Obligations** | Reserved for scheduled payments and targets |
| **Available** | What you can freely spend |

**Available** is calculated as: `max(0, Balance - Obligations)` where `Balance = Rollover + Activity + Budget`

### Status Indicators

A colored dot (●) shows funding status:
- **Red**: Overspent or can't cover scheduled payments
- **Yellow**: Partially funded
- **Green**: Fully funded

### Inflow Categories

Press `O` to mark income sources (salary, etc.) as inflow categories:
- Shows `↓` indicator
- Contributes to "Inflow" in header stats
- Balance rolls into global available funds

### Savings Targets

Set a target to save toward a goal:
1. Press `t` on a category
2. Enter target amount (e.g., 1200)
3. Enter target date (YYYY-MM)

The system calculates monthly contributions needed and shows progress in the details panel.

## Spiir Integration

Sync transactions from Nordic banks via Spiir:

1. Go to Settings (`4`)
2. Enter your Spiir username and password
3. Press `Ctrl+S` from any view to sync

The footer shows sync status with a colored indicator.

## Data Storage

SQLite database location:
- **macOS**: `~/Library/Application Support/shellout/transactions.db`
- **Linux**: `~/.local/share/shellout/transactions.db`
- **Windows**: `%APPDATA%\shellout\transactions.db`

### Budget Start Date

In Settings, you can set a budget start date to exclude historical transactions from budget calculations. Useful when starting fresh or migrating from another tool.

## Troubleshooting

### Build fails with "edition 2024 is unstable"

You need Rust 1.85 or later. Update with:

```bash
rustup update stable
```

### Import fails with JSON parse error

Ensure your JSON is valid and uses PascalCase field names:
- `Id`, `Date`, `Description`, `Amount`, `Balance`, `Currency`, `Account`

Use a JSON validator if unsure:

```bash
python -m json.tool transactions.json > /dev/null
```

### Category suggestions are poor

Suggestions improve over time as you categorize more transactions. The system learns from:
- Payee name similarity (60% weight)
- Account patterns (20% weight)
- Amount similarity (10% weight)
- Recent categorizations (10% weight)

### Transactions not showing

Check:
1. Account filter in the sidebar (select "All Accounts")
2. Hidden approved transactions (press `H` to show all)
3. Search filter is cleared (press `Esc`)

### Database corruption

If the database becomes corrupted:

```bash
# Backup
cp ~/Library/Application\ Support/shellout/transactions.db ~/transactions.db.bak

# Delete and reimport
rm ~/Library/Application\ Support/shellout/transactions.db
shellout import your-transactions.json
```

### Terminal rendering issues

Ensure your terminal:
- Supports Unicode (for icons like ✓, →, ●)
- Uses a monospace font with good Unicode coverage
- Has at least 80 columns width

Recommended terminals: iTerm2 (macOS), Alacritty, Kitty, WezTerm

## Development

```bash
cargo build              # Debug build
cargo build --release    # Release build
cargo test               # Run tests (693 tests)
cargo fmt                # Format code (required before commits)
```

### Project Structure

```
src/
  main.rs       # CLI entry, argument parsing
  models.rs     # Transaction, Account structs
  db.rs         # SQLite operations
  picker.rs     # Category picker with fuzzy search
  suggestion.rs # Smart category suggestions
  recurring.rs  # Recurring transaction detection
  budget.rs     # Budget view and calculations
  settings.rs   # Settings management
  history.rs    # Navigation history
  sync.rs       # Spiir integration
  app.rs        # TUI application
```

## License

MIT
