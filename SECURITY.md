# Security Policy

## Reporting Vulnerabilities

If you discover a security vulnerability, please report it responsibly:

1. **Do not** open a public GitHub issue
2. Email the maintainer directly (see the repository's GitHub profile for contact info)
3. Include a description of the vulnerability and steps to reproduce

You should receive a response within 72 hours. Please allow time for a fix before public disclosure.

## Known Security Considerations

### Credential Storage

Spiir sync credentials (username and password) are stored **in plain text** in the SQLite database. This is a known limitation.

**Mitigations:**
- Restrict file permissions on the database: `chmod 600 <db-path>`
- Do not share or commit the database file
- Clear credentials via Settings (`4`) by pressing `x` on each Spiir field when no longer needed

### API Key

The `shellout-server` uses a bearer token (`SHELLOUT_API_KEY`) for authentication:

- The key is generated automatically during `shellout-server init`
- Pass it via environment variable -- do not hard-code it in source or commit it to version control
- The TUI stores the key in `~/.config/shellout/config.toml` -- ensure this file has appropriate permissions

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
