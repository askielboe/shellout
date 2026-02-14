# Shellout

A terminal-based personal finance application for viewing, categorizing, and budgeting transactions. Inspired by [YNAB](https://www.ynab.com/), Shellout helps you track spending, assign budgets, and understand where your money goes -- all from the command line.

## Features

- **Transaction Management** -- Import, view, and categorize transactions with fuzzy search
- **Zero-Based Budgeting** -- Assign every dollar a job with monthly budgets per category
- **Savings Targets** -- Set goals with target amounts and dates, track progress over time
- **Scheduled Transactions** -- Track recurring payments, auto-detect patterns from history
- **Smart Suggestions** -- Category suggestions based on payee, account, and spending patterns
- **Spiir Integration** -- Sync transactions directly from Nordic banks via [Spiir](https://spiir.dk)
- **Multiple Accounts** -- Manage and filter by accounts, archive unused ones

## Getting Started

### Prerequisites

You need one of the following to set up the development environment:

- **[Nix](https://nixos.org/download/)** (recommended) -- handles all dependencies automatically
- **Rust 1.85+** -- if you prefer a manual setup

### Setup with Nix (recommended)

The project includes a `flake.nix` that provides Rust, `just`, coverage tools, and everything else needed for development.

```bash
git clone https://github.com/askielboe/shellout.git
cd shellout

# Enter the dev shell (downloads and configures all dependencies)
nix develop

# Or, if you use direnv, allow it once and the shell activates automatically:
direnv allow
```

Once inside the dev shell, build and run:

```bash
just build    # Build release binary
just run      # Run the TUI
just test     # Run tests
just check    # Format + lint + test
```

Run `just` with no arguments to see all available commands.

### Setup without Nix

Install Rust 1.85+ via [rustup](https://rustup.rs/):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup update stable   # ensure 1.85+
```

Install [just](https://github.com/casey/just) (task runner):

```bash
cargo install just
```

Then build and run:

```bash
cargo build --release
./target/release/shellout
```

Optionally install development tools (coverage, mutation testing):

```bash
just setup
```

## Usage

### Import transactions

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

| Field | Required | Description |
|-------|----------|-------------|
| `Date` | yes | Transaction date (`YYYY-MM-DD`) |
| `Description` | yes | Payee name |
| `Amount` | yes | Negative for expenses, positive for income |
| `Id` | no | Unique identifier (auto-generated hash if missing) |
| `Balance` | no | Account balance after transaction |
| `Currency` | no | Currency code |
| `Account` | no | Account name |

### Launch the TUI

```bash
shellout
```

### Basic workflow

1. **Categorize** -- Navigate with `j/k`, press `c` to assign a category. Smart suggestions appear automatically.
2. **Budget** -- Press `1` for Budget view. Press `b` on a category to set a monthly budget.
3. **Review** -- Press `Space` to approve transactions. Press `H` to hide approved ones.
4. **Targets** -- Press `t` on a category to set a savings target with a date.

## Spiir Sync

Shellout can sync transactions directly from [Spiir](https://spiir.dk), a Nordic bank aggregation service. There are two sync methods:

### Built-in sync (HTTP)

Configure credentials in the Settings view (`4`):

1. Set **Spiir Username** (your login email)
2. Set **Spiir Password**

Then press `Ctrl+S` from any view. The footer shows sync status:

- Spinner -- sync in progress
- Green dot with timestamp -- last sync succeeded
- Red dot -- sync failed

### Script-based sync (Playwright)

For cases where the built-in HTTP sync doesn't work, a Python script using Playwright is included:

```bash
export SPIIR_USERNAME="you@example.com"
export SPIIR_PASSWORD="your-password"

python scripts/sync_spiir.py spiir_export.json
shellout import spiir_export.json
```

This requires Python 3 and `playwright` (`pip install playwright && playwright install chromium`).

## Secrets and Credentials

Shellout stores Spiir credentials in the SQLite database in **plain text**. Keep these points in mind:

- **Database location**:
  - macOS: `~/Library/Application Support/shellout/transactions.db`
  - Linux: `~/.local/share/shellout/transactions.db`
- The database file contains both your financial data and (if configured) your Spiir username and password.
- **Do not** commit or share the database file.
- If using the Playwright sync script, pass credentials via environment variables (`SPIIR_USERNAME`, `SPIIR_PASSWORD`) rather than hardcoding them.
- Consider restricting file permissions on the database:
  ```bash
  chmod 600 ~/.local/share/shellout/transactions.db
  ```

If you clear your credentials, use Settings (`4`) and press `x` on each Spiir field.

## Key Bindings

Press `?` in the TUI for a full keybindings reference. Here are the essentials:

### Global

| Key | Action |
|-----|--------|
| `1/2/3/4` | Switch views: Budget / Transactions / Schedule / Settings |
| `Ctrl+e` | Toggle account panel |
| `Tab` | Switch focus between panels |
| `Ctrl+Q` | Quit |
| `?` | Show keybindings help |

### Navigation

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
| `Space` | Toggle approved (checkmark) |
| `m` | Toggle next month |
| `H` | Hide/show approved transactions |
| `s` | Find similar transactions |
| `S` | Create schedule from transaction |
| `u` / `Ctrl+r` | Undo / Redo |
| `o/O` | Cycle sort column / Toggle sort direction |

### Budget View

| Key | Action |
|-----|--------|
| `h/l` or arrows | Navigate months |
| `.` | Go to current month |
| `b` | Set monthly budget |
| `B` | Bulk budget assignment |
| `t` | Set savings target |
| `n/N` | Add category / header |
| `Enter` | Show category details |
| `J/K` | Reorder categories |

## Budget Concepts

### Zero-based budgeting

Every dollar gets assigned a job. The Budget view shows four columns per category:

| Column | Meaning |
|--------|---------|
| **Budget** | Amount budgeted this month |
| **Activity** | Actual spending or income |
| **Obligations** | Reserved for scheduled payments and targets |
| **Available** | What you can freely spend (`max(0, Balance - Obligations)`) |

### Status indicator

A colored dot at the end of each row:

- **Red** -- can't cover scheduled payments
- **Yellow** -- payments covered but savings obligations not met this month
- **Green** -- fully funded

### Inflow categories

Press `O` to mark income sources. Their balance flows into the global pool of funds available to assign.

## Data Storage

SQLite database, created automatically on first run:

| Platform | Path |
|----------|------|
| macOS | `~/Library/Application Support/shellout/transactions.db` |
| Linux | `~/.local/share/shellout/transactions.db` |
| Windows | `%APPDATA%\shellout\transactions.db` |

Logs are written to a `logs/` subdirectory in the same location (daily rolling).

## Development

### Available commands

All tasks are managed through `just`. Run `just` for the full list:

```bash
just test             # Run tests
just check            # Format + lint + test
just coverage         # HTML coverage report
just coverage-check   # Verify 70% threshold
just mutants          # Mutation testing on critical modules
just mutants-diff     # Mutation testing on recent changes
just clean            # Remove build artifacts
```

### Project structure

```
src/
  main.rs          # CLI entry point
  models.rs        # Transaction, Account data types
  db/              # SQLite operations
  repository/      # Repository traits and implementations
  picker.rs        # Category picker with fuzzy search
  suggestion.rs    # Category suggestion scoring
  recurring.rs     # Recurring transaction detection
  budget.rs        # Budget view logic
  settings.rs      # Settings management
  sync.rs          # Spiir integration
  app/             # TUI application (state, rendering, key handling)
```

### Nix flake outputs

The `flake.nix` provides:

- **`devShells.default`** -- Development shell with Rust toolchain, `just`, `cargo-llvm-cov`, `cargo-mutants`, and `rust-analyzer`. Enter with `nix develop` or via direnv.
- **`packages.default`** -- Builds the `shellout` binary. Run `nix build` to produce `./result/bin/shellout`.

### CI

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| `coverage.yml` | Push / PR | Coverage report + 70% threshold |
| `mutation.yml` | Weekly / PR / Manual | Mutation testing for test quality |

## Troubleshooting

**Build fails with "edition 2024 is unstable"** -- You need Rust 1.85+. Use `nix develop` to get the correct version automatically, or run `rustup update stable`.

**Import fails with JSON parse error** -- Ensure fields use PascalCase (`Id`, `Date`, `Description`, `Amount`). Validate with `python -m json.tool transactions.json > /dev/null`.

**Category suggestions are poor** -- Suggestions improve as you categorize more transactions. The system weighs payee similarity (60%), account (20%), amount (10%), and recency (10%).

**Terminal rendering issues** -- Use a terminal with Unicode support and a monospace font. Recommended: Alacritty, Kitty, WezTerm, iTerm2 (macOS).

## License

MIT
