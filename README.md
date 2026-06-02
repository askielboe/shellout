# Shellout

A terminal-based personal finance application for viewing, categorizing, and budgeting transactions. Inspired by [YNAB](https://www.ynab.com/), Shellout helps you track spending, assign budgets, and understand where your money goes -- all from the command line.

## Features

- **Transaction Management** -- Import, view, and categorize transactions with fuzzy search
- **Zero-Based Budgeting** -- Assign every dollar a job with monthly budgets per category
- **Savings Targets** -- Set goals with target amounts and dates, track progress over time
- **Scheduled Transactions** -- Track recurring payments, auto-detect patterns from history
- **Smart Suggestions** -- Category suggestions based on payee, account, and spending patterns
- **Synci Integration** -- Sync transactions directly from your banks via [Synci](https://www.synci.io)
- **Multiple Accounts** -- Manage and filter by accounts, archive unused ones

## Architecture

Local-first: a single Rust TUI binary that owns a SQLite database on disk.
One-way idempotent import from the Synci REST API. No server, no
other clients, no sync. Runs entirely offline once data is imported.

```
                  +-----------------+
                  |   shellout-tui  |  (ratatui terminal UI)
                  |  +-----------+  |
                  |  |  SQLite   |  |  (local file, source of truth)
                  |  +-----------+  |
                  +-----------------+
                           ^
                           | one-way import
                           |
                  +-----------------+
                  |  Synci bank     |  (https://api.synci.io)
                  |   aggregation   |
                  +-----------------+
```

The project is a Cargo workspace with two crates:

| Crate | Description |
|-------|-------------|
| `shellout-core` | Shared library — budget calculations, all SQLite read/write operations, fuzzy matching, category suggestion, recurring detection |
| `shellout-tui` | TUI binary — opens the local SQLite DB, drives the Synci client, runs the ratatui UI |

See [docs/architecture.md](docs/architecture.md) for the full architecture description.

## Getting Started

### Prerequisites

You need one of the following:

- **[Nix](https://nixos.org/download/) + [devenv](https://devenv.sh)** (recommended) -- handles all dependencies automatically
- **Rust 1.85+** -- if you prefer a manual setup

### Setup with Nix / devenv (recommended)

The project uses [devenv](https://devenv.sh) (`devenv.nix`) with [direnv](https://direnv.net/) integration to provide Rust, `just`, coverage tools, and everything else needed for development.

```bash
git clone https://github.com/askielboe/shellout.git
cd shellout

# Enter the dev shell (downloads and configures all dependencies)
devenv shell

# Or, if you use direnv, allow it once and the shell activates automatically:
direnv allow
```

Once inside the dev shell:

```bash
just build    # Build release binaries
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

Then build:

```bash
cargo build --release
```

### Running

```bash
./target/release/shellout                    # launch the TUI
./target/release/shellout import file.json   # import transactions from JSON
./target/release/shellout synci-fetch out.json   # fetch transactions from Synci
```

The TUI opens (or creates) the SQLite database at
`~/Library/Application Support/shellout/transactions.db` (macOS) on first run.
Override the path with `db_path` in `~/.config/shellout/config.toml`.

Optionally install coverage tools (included automatically in devenv):

```bash
cargo install cargo-llvm-cov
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
    "Currency": "USD",
    "AccountName": "Checking",
    "CategoryName": "Groceries"
  }
]
```

| Field | Required | Description |
|-------|----------|-------------|
| `Date` | yes | Transaction date (`YYYY-MM-DD`) |
| `Description` | yes | Payee name |
| `Amount` | yes | Negative for expenses, positive for income |
| `Id` | no | Unique identifier (auto-generated hash if missing) |
| `Currency` | no | Currency code |
| `AccountName` | no | Account name |
| `CategoryName` | no | Category as supplied by the source |

### Basic workflow

1. **Categorize** -- Navigate with `j/k`, press `c` to assign a category. Smart suggestions appear automatically.
2. **Budget** -- Press `Ctrl+1` for Budget view. Press `b` on a category to set a monthly budget.
3. **Review** -- Press `Space` to approve transactions. Press `H` to hide approved ones.
4. **Targets** -- Press `t` on a category to set a savings target with a date.

## Key Bindings

Press `?` in the TUI for a full keybindings reference. Here are the essentials:

### Global

| Key | Action |
|-----|--------|
| `Ctrl+1/2/3/4` | Switch views: Budget / Transactions / Schedule / Settings |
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
| `1/2/3` | Approve inline suggestion #1/#2/#3 (selected uncategorized row) |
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

## Synci Sync

Shellout can fetch transactions directly from [Synci](https://www.synci.io), a bank aggregation service.

Generate a Personal Access Token in the Synci dashboard (Developers → Tokens),
then set it as **Synci Token** in the Settings view (`4`).

The token field accepts either a literal token or a [1Password](https://1password.com/)
secret reference like `op://Private/Synci/API Tokens/shellout`. References
starting with `op://` are resolved at sync time by shelling out to the `op`
CLI, so no plaintext secret needs to live on disk.

Then press `Ctrl+S` from any view. The TUI fetches your accounts and booked
transactions from the Synci REST API (Bearer auth) and imports them into the
local SQLite DB. The footer shows status:

- Spinner -- fetch in progress
- Green dot with timestamp -- last fetch succeeded
- Red dot -- fetch failed

**Switching from a previous source (no duplicate imports):** the first sync over a
database that already has transactions pins an import cutover at your newest
existing transaction's date (stored as `synci_import_after` in the config). Synci
transactions on or before that date are skipped -- they were already imported
under their old IDs -- so the historical overlap isn't duplicated. Later syncs are
unaffected. Clear `synci_import_after` to re-import the overlap.

To leave a Synci account out of shellout entirely, list its Synci name in
`synci_exclude_accounts` (e.g. `synci_exclude_accounts = ["Budget"]`) — that
account and its transactions are skipped on every sync.

You can also fetch without launching the TUI:

```bash
shellout synci-fetch                 # JSON to stdout
shellout synci-fetch today.json      # JSON to a file
shellout import today.json           # import that JSON into the local DB
```

The token lives in `~/.config/shellout/config.toml` (as `synci_token`).
See [SECURITY.md](SECURITY.md) for the implications.

## Data Storage

| Component | Path |
|-----------|------|
| SQLite database | `~/Library/Application Support/shellout/transactions.db` (macOS) |
| TUI config | `~/.config/shellout/config.toml` |
| Logs | `~/Library/Application Support/shellout/logs/shellout.log` (daily rolling) |

Override the database path with `db_path` in the config file.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full development guide including environment setup, testing, code style, and PR process.

### Quick start

```bash
just test             # Run tests
just check            # Format + lint + test
just coverage         # HTML coverage report
just coverage-check   # Verify 70% threshold
just clean            # Remove build artifacts
```


### CI

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| `ci.yml` | Push/PR | Formatting, linting, build, tests |

## Troubleshooting

**Build fails with "edition 2024 is unstable"** -- You need Rust 1.85+. Use `devenv shell` to get the correct version automatically, or run `rustup update stable`.

**Import fails with JSON parse error** -- Ensure fields use PascalCase (`Id`, `Date`, `Description`, `Amount`). Validate with `python -m json.tool transactions.json > /dev/null`.

**Category suggestions are poor** -- Suggestions improve as you categorize more transactions. The system weighs payee similarity (60%), account (20%), amount (10%), and recency (10%).

**Terminal rendering issues** -- Use a terminal with Unicode support and a monospace font. Recommended: Alacritty, Kitty, WezTerm, iTerm2 (macOS).

## License

MIT
