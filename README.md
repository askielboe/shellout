# Shellout

A terminal-based personal finance application for viewing, categorizing, and budgeting transactions.

## Features

- Import transactions from JSON exports
- Categorize transactions with fuzzy search
- Budget view with monthly spending by category
- Set monthly allowances and savings targets
- Reconcile transactions against bank statements
- Archive unused accounts
- Scheduled transactions tracking

## Installation

```bash
cargo build --release
```

The binary will be at `./target/release/shellout`.

## Usage

### Import Transactions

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
    "Currency": "USD"
  }
]
```

### Run the TUI

```bash
shellout
```

## Key Bindings

### Navigation
| Key | Action |
|-----|--------|
| `j/k` | Move down/up |
| `h/l` | Move left/right (months in budget view) |
| `d/u` | Half-page down/up |
| `g/G` | Go to top/bottom |
| `Tab` | Switch focus between panels |
| `Ctrl+e` | Toggle account panel |
| `q` | Quit |

### Transaction View
| Key | Action |
|-----|--------|
| `c` | Change category |
| `Space` | Toggle cleared status |
| `R` | Start reconciliation |

### Budget View
| Key | Action |
|-----|--------|
| `b` | Set monthly allowance |
| `t` | Set savings target |
| `n` | Add section header |
| `x` | Delete header |
| `J/K` | Reorder categories |
| `Enter` | Show category details |

## Budget Features

### Allowances

Set a monthly spending budget for any category. Press `b` on a category to choose from:
- Average spending (12/6/3 months)
- Last month's allowance
- Manual entry

The "Remaining" column shows your allowance minus actual spending.

### Savings Targets

Save toward goals over time. Press `t` on a category to set:
- **Target Amount**: Total to save (e.g., 1200 for a vacation fund)
- **Target Date**: When to reach the goal (YYYY-MM)

The "To Assign" column shows the monthly contribution needed:

| Color | Meaning |
|-------|---------|
| Gray | No targets or scheduled payments |
| Yellow | Partial - need to assign more |
| Blue | Scheduled payments covered |
| Green | Fully funded |

## Reconciliation

Match your records against bank statements:

1. Mark transactions as cleared with `Space` (shows ✓)
2. Press `R` and enter your statement balance
3. If balances match, press Enter to lock transactions (shows 🔒)

## Data Storage

Data is stored in SQLite at:
- macOS: `~/Library/Application Support/shellout/transactions.db`
- Linux: `~/.local/share/shellout/transactions.db`

## License

MIT
