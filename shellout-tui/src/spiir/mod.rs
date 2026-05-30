//! Spiir bank-export client.
//!
//! Logs into <https://mine.spiir.dk>, drives the form-based auth flow (CSRF
//! token extracted from the login page, posted back with the credentials),
//! and downloads all transactions as a raw JSON dump from
//! `/Profile/ExportAllPostingsToJson`. Returns the JSON string for the
//! caller — typically [`shellout_core::db::import_transactions`] — to parse
//! and apply.
//!
//! This module is the relocated home of what used to live at
//! `shellout-server/src/spiir.rs`. The async/`reqwest` flavour is replaced
//! by the blocking variant since the TUI is synchronous; behaviour is
//! otherwise preserved. See `docs/teardown/01-keepers-and-demolition.md`
//! list B1 for the move record.

use reqwest::blocking::Client;
use std::time::Duration;

/// The canonical Spiir host. Tests use [`sync_spiir_with_base`] to point at
/// a `tiny_http` mock instead.
const SPIIR_BASE_URL: &str = "https://mine.spiir.dk";

/// Downloads all transactions from Spiir as a JSON string.
///
/// Performs a three-step blocking HTTP dance: GET the login page to pull
/// the CSRF token, POST the credentials, then GET the export endpoint.
/// Cookies are persisted across requests via [`Client`]'s cookie store.
///
/// Returns the raw JSON dump on success, a human-readable error message
/// on any failure. The caller usually pipes this directly into
/// [`shellout_core::db::import_transactions`].
pub fn sync_spiir(username: &str, password: &str) -> Result<String, String> {
    sync_spiir_with_base(SPIIR_BASE_URL, username, password)
}

/// [`sync_spiir`] with an injectable base URL.
///
/// `pub(crate)` because the only legitimate caller outside tests is
/// [`sync_spiir`] itself. Tests spin up a local `tiny_http` server and
/// pass its URL to characterise the full login + fetch flow without
/// hitting the real Spiir host.
pub(crate) fn sync_spiir_with_base(
    base_url: &str,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let client = Client::builder()
        .cookie_store(true)
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36")
        .redirect(reqwest::redirect::Policy::limited(10))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {}", e))?;

    let login_page = client
        .get(format!("{}/log-ind", base_url))
        .send()
        .map_err(|e| format!("Failed to fetch login page: {}", e))?;

    if !login_page.status().is_success() {
        return Err(format!(
            "Login page returned status: {}",
            login_page.status()
        ));
    }

    let html = login_page
        .text()
        .map_err(|e| format!("Failed to read login page: {}", e))?;

    let csrf_token = extract_csrf_token(&html)?;

    let login_resp = client
        .post(format!("{}/log-ind", base_url))
        .form(&[
            ("Email", username),
            ("Password", password),
            ("RememberEmail", "false"),
            ("__RequestVerificationToken", csrf_token.as_str()),
        ])
        .send()
        .map_err(|e| format!("Login request failed: {}", e))?;

    let final_url = login_resp.url().to_string();
    let body = login_resp
        .text()
        .map_err(|e| format!("Failed to read login response: {}", e))?;

    if body.contains("Forkert") || body.contains("ugyldig") {
        return Err("Login failed: invalid credentials".to_string());
    }

    if !final_url.contains("overblik") && !body.contains("Log ud") && !body.contains("Overblik") {
        return Err("Login failed: unexpected response".to_string());
    }

    let export_resp = client
        .get(format!("{}/Profile/ExportAllPostingsToJson", base_url))
        .send()
        .map_err(|e| format!("Export request failed: {}", e))?;

    if !export_resp.status().is_success() {
        return Err(format!("Export returned status: {}", export_resp.status()));
    }

    let json_data = export_resp
        .text()
        .map_err(|e| format!("Failed to read export data: {}", e))?;

    if !json_data.starts_with('[') {
        return Err("Export did not return valid JSON".to_string());
    }

    Ok(json_data)
}

/// Extracts the CSRF token from the Spiir login page HTML.
///
/// Looks for `<input name="__RequestVerificationToken" value="..." />` and
/// returns the `value` attribute. Errors if either the selector parse or
/// the lookup fails.
pub fn extract_csrf_token(html: &str) -> Result<String, String> {
    let document = scraper::Html::parse_document(html);
    let selector = scraper::Selector::parse("input[name='__RequestVerificationToken']")
        .map_err(|_| "Invalid selector")?;

    document
        .select(&selector)
        .next()
        .and_then(|el| el.value().attr("value"))
        .map(|s| s.to_string())
        .ok_or_else(|| "CSRF token not found".to_string())
}

#[cfg(test)]
mod tests;
