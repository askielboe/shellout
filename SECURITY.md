# Security Policy

## Reporting Vulnerabilities

If you discover a security vulnerability, please report it responsibly:

1. **Do not** open a public GitHub issue
2. [Report it privately](https://github.com/askielboe/shellout/security/advisories/new) via GitHub's private vulnerability reporting
3. Include a description of the vulnerability and steps to reproduce

This is a personal project maintained on a best-effort basis. Please allow time for a fix before public disclosure.

## Known Security Considerations

### Credential Storage

The Synci Personal Access Token used for sync is stored as the `synci_token`
field in `~/.config/shellout/config.toml`. If set to a literal token, it lives
**in plain text** in that file.

**Mitigations:**
- Store the token in [1Password](https://1password.com/) and set `synci_token`
  to an `op://` secret reference (e.g. `op://Private/Synci/API Tokens/shellout`).
  The reference is resolved at sync time via the `op` CLI, so no plaintext
  token need ever touch disk.
- Restrict file permissions on the config file: `chmod 600 ~/.config/shellout/config.toml`
- Do not share or commit the config file
- Clear the token via Settings (`Ctrl+4`) by pressing `x` on the Synci Token field when no longer needed

### Database

The SQLite database contains all financial transaction data:

| Platform | Default Path |
|----------|-------------|
| macOS | `~/Library/Application Support/shellout/transactions.db` |
| Linux | `~/.local/share/shellout/transactions.db` |

- Restrict file permissions: `chmod 600 <db-path>`
- Do not commit or share the database file
- Back up regularly -- it is the single source of truth for all data

## Supported Versions

Only the latest version receives security updates. There are no LTS releases.
