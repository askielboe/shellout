//! Synci REST API client.
//!
//! Pulls transactions and account balances from the Synci bank-aggregation API
//! (<https://api.synci.io>) using a Personal Access Token, and shapes them into
//! the JSON import format consumed by [`shellout_core::db::import_transactions`]
//! plus the per-account balances persisted via `save_account_balances`.
//!
//! Synci transactions carry no running balance, so the per-account `cleared`
//! balance from the accounts endpoint is the single source of truth for
//! net-worth calculations (see `calculate_net_worth`).
//!
//! The exact pagination parameters and field names are not in Synci's public
//! docs; the response shapes below are tolerant (defaults everywhere) and the
//! mapping is confined to [`fetch_with_base`] so it is easy to adjust once
//! confirmed against a live token.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use reqwest::blocking::Client;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;

use crate::models::Account;

/// Canonical Synci API host. Tests pass a `tiny_http` mock URL to
/// [`fetch_with_base`] instead.
const API_BASE: &str = "https://api.synci.io";

/// Page size for the paginated transactions endpoint. Large pages keep us well
/// under the 100 req/min rate limit.
const PAGE_SIZE: usize = 500;

/// Result of a Synci sync: transactions as an import-ready JSON array, plus the
/// current per-account balances.
pub struct SyncData {
    pub transactions_json: String,
    pub accounts: Vec<Account>,
}

// --- Synci API response shapes -------------------------------------------------

#[derive(serde::Deserialize)]
struct AccountsResponse {
    #[serde(default)]
    data: Vec<SynciAccount>,
}

#[derive(serde::Deserialize)]
struct SynciAccount {
    id: i64,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    custom_name: Option<String>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    balance: Option<SynciBalance>,
}

#[derive(serde::Deserialize)]
struct SynciBalance {
    #[serde(default)]
    cleared: Option<f64>,
    #[serde(default)]
    available: Option<f64>,
}

#[derive(serde::Deserialize)]
struct TransactionsResponse {
    #[serde(default)]
    data: Vec<SynciTransaction>,
}

#[derive(serde::Deserialize)]
struct SynciTransaction {
    id: i64,
    /// Stringified decimal, e.g. "-42.50".
    #[serde(default)]
    amount: Option<String>,
    #[serde(default)]
    currency: Option<String>,
    /// Absent → assume booked (the list endpoint may omit it); an explicit
    /// `false` (pending) is skipped.
    #[serde(default = "default_true")]
    booked: bool,
    /// Foreign key to [`SynciAccount::id`].
    #[serde(default)]
    financial_account_id: Option<i64>,
    /// Enriched/normalised fields (date, payee, description).
    #[serde(default)]
    mapped_fields: Option<SynciMapped>,
    #[serde(default)]
    booking_date: Option<String>,
    #[serde(default)]
    value_date: Option<String>,
}

#[derive(serde::Deserialize)]
struct SynciMapped {
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    payee: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

fn default_true() -> bool {
    true
}

/// Import-format record (PascalCase) consumed by
/// [`shellout_core::db::import_transactions`] via its `JsonTransaction`.
#[derive(serde::Serialize)]
#[serde(rename_all = "PascalCase")]
struct ImportTx {
    id: String,
    account_name: String,
    date: String,
    description: String,
    category_name: String,
    amount: f64,
    currency: String,
}

/// Fetches transactions + balances from Synci.
///
/// `token` is either a literal Personal Access Token or an `op://` 1Password
/// reference, resolved at call time via the `op` CLI (keeping the secret off
/// disk). `import_after` (a `YYYY-MM-DD` date) drops transactions dated on or
/// before it — used at a bank-source cutover so the historical overlap
/// already in the local DB isn't re-imported under Synci's different IDs.
/// `exclude_accounts` drops whole accounts (matched by Synci's account name)
/// along with their transactions.
pub fn fetch(
    token: &str,
    import_after: Option<&str>,
    exclude_accounts: &[String],
) -> Result<SyncData, String> {
    let token = resolve_token(token)?;
    fetch_with_base(API_BASE, &token, import_after, exclude_accounts)
}

/// Resolves an `op://` reference via the 1Password CLI; passes a literal token
/// through unchanged.
fn resolve_token(token: &str) -> Result<String, String> {
    if !token.starts_with("op://") {
        return Ok(token.to_string());
    }
    let output = std::process::Command::new("op")
        .args(["read", token])
        .output()
        .map_err(|e| {
            format!("Failed to run the 1Password CLI `op` (installed and signed in?): {e}")
        })?;
    if !output.status.success() {
        return Err(format!(
            "`op read {token}` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// [`fetch`] with an injectable base URL (tests point this at a mock server).
///
/// `token` must already be a literal token (no `op://` resolution here).
pub(crate) fn fetch_with_base(
    base_url: &str,
    token: &str,
    import_after: Option<&str>,
    exclude_accounts: &[String],
) -> Result<SyncData, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    // 1. Accounts → id→name/currency lookups + current balances (the anchor).
    let accounts_resp: AccountsResponse = get_json(
        &client,
        token,
        &format!("{base_url}/api/v1/banks/accounts"),
        &[],
    )?;

    let mut name_by_id: HashMap<i64, String> = HashMap::new();
    let mut currency_by_id: HashMap<i64, String> = HashMap::new();
    let mut excluded_ids: HashSet<i64> = HashSet::new();
    let mut accounts: Vec<Account> = Vec::with_capacity(accounts_resp.data.len());
    for a in accounts_resp.data {
        let name = a
            .custom_name
            .or(a.display_name)
            .or(a.name)
            .unwrap_or_else(|| a.id.to_string());
        if exclude_accounts.iter().any(|e| e == &name) {
            excluded_ids.insert(a.id);
            continue;
        }
        let currency = a.currency.unwrap_or_else(|| "DKK".to_string());
        let cleared = a
            .balance
            .and_then(|b| b.cleared.or(b.available))
            .unwrap_or(0.0);
        name_by_id.insert(a.id, name.clone());
        currency_by_id.insert(a.id, currency.clone());
        accounts.push(Account {
            name,
            balance: Decimal::from_f64(cleared).unwrap_or(Decimal::ZERO),
            currency,
        });
    }

    // 2. Transactions (paged); keep booked only; map to the import shape.
    let mut import_txs: Vec<ImportTx> = Vec::new();
    let mut page = 1usize;
    loop {
        let resp: TransactionsResponse = get_json(
            &client,
            token,
            &format!("{base_url}/api/v1/banks/transactions"),
            &[
                ("page[number]", page.to_string()),
                ("page[size]", PAGE_SIZE.to_string()),
            ],
        )?;
        let count = resp.data.len();
        for t in resp.data {
            if !t.booked {
                continue;
            }
            if let Some(id) = t.financial_account_id
                && excluded_ids.contains(&id)
            {
                continue;
            }
            let mapped = t.mapped_fields.unwrap_or(SynciMapped {
                date: None,
                payee: None,
                description: None,
            });
            // Date: prefer the mapped/normalised date, else booking/value date.
            // Truncate to YYYY-MM-DD (defensive against a timestamp suffix).
            let date = mapped
                .date
                .or(t.booking_date)
                .or(t.value_date)
                .map(|d| d.chars().take(10).collect::<String>());
            let Some(date) = date else {
                // No date → cannot place the transaction in a month; skip.
                continue;
            };
            // Cutover: skip anything on or before the migration boundary — the
            // previous source already imported it under its own IDs.
            if let Some(after) = import_after
                && date.as_str() <= after
            {
                continue;
            }
            // Amount arrives as a stringified decimal (e.g. "-42.50").
            let Some(amount) = t.amount.as_deref().and_then(|s| s.parse::<f64>().ok()) else {
                continue;
            };
            let account_name = t
                .financial_account_id
                .and_then(|id| name_by_id.get(&id).cloned())
                .unwrap_or_default();
            let description = mapped.payee.or(mapped.description).unwrap_or_default();
            let currency = t
                .currency
                .or_else(|| {
                    t.financial_account_id
                        .and_then(|id| currency_by_id.get(&id).cloned())
                })
                .unwrap_or_else(|| "DKK".to_string());
            import_txs.push(ImportTx {
                id: t.id.to_string(),
                account_name,
                date,
                description,
                category_name: String::new(),
                amount,
                currency,
            });
        }
        if count < PAGE_SIZE {
            break;
        }
        page += 1;
        // Safety cap against an API that never returns a short page.
        if page > 1000 {
            break;
        }
    }

    let transactions_json = serde_json::to_string(&import_txs)
        .map_err(|e| format!("Failed to serialize transactions: {e}"))?;

    Ok(SyncData {
        transactions_json,
        accounts,
    })
}

/// GETs `url` with bearer auth + query params and deserializes the JSON body.
fn get_json<T: serde::de::DeserializeOwned>(
    client: &Client,
    token: &str,
    url: &str,
    query: &[(&str, String)],
) -> Result<T, String> {
    let resp = client
        .get(url)
        .bearer_auth(token)
        .header(reqwest::header::ACCEPT, "application/json")
        .query(query)
        .send()
        .map_err(|e| format!("Request to {url} failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("{url} returned status {}", resp.status()));
    }
    let body = resp
        .text()
        .map_err(|e| format!("Failed to read response from {url}: {e}"))?;
    serde_json::from_str(&body).map_err(|e| format!("Failed to parse response from {url}: {e}"))
}

#[cfg(test)]
mod tests;
