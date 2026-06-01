//! Synci client tests — accounts/transactions mapping, pagination, the
//! booked-only filter, and the import cutover, driven against a `tiny_http`
//! mock so the full fetch flow runs without hitting the real API. Fixtures
//! mirror Synci's real response shapes (numeric ids, stringified amounts,
//! `mapped_fields`, `financial_account_id`, `{data, links, meta}` envelope).

use super::*;
use rust_decimal_macros::dec;
use shellout_core::models::JsonTransaction;
use std::thread;
use tiny_http::{Response, Server};

/// Spins up a Synci-shaped mock on an ephemeral port. The accounts endpoint
/// always returns `accounts_json`; successive transactions requests return
/// `pages[0]`, `pages[1]`, … and an empty page once `pages` is exhausted.
/// Returns the base URL the client should hit.
fn spawn_mock(accounts_json: String, pages: Vec<String>) -> String {
    let server = Server::http("127.0.0.1:0").unwrap();
    let base_url = format!("http://{}", server.server_addr().to_ip().unwrap());

    thread::spawn(move || {
        let mut tx_request = 0usize;
        for req in server.incoming_requests() {
            let url = req.url().to_string();
            if url.starts_with("/api/v1/banks/accounts") {
                let _ = req.respond(Response::from_string(accounts_json.clone()));
            } else if url.starts_with("/api/v1/banks/transactions") {
                let body = pages
                    .get(tx_request)
                    .cloned()
                    .unwrap_or_else(|| r#"{"data":[]}"#.to_string());
                tx_request += 1;
                let _ = req.respond(Response::from_string(body));
            } else {
                let _ = req.respond(Response::from_string("not found").with_status_code(404));
            }
        }
    });

    base_url
}

fn page(txs: &[String]) -> String {
    format!(r#"{{"data":[{}]}}"#, txs.join(","))
}

/// A transaction in Synci's real shape: numeric `id`/`financial_account_id`,
/// stringified `amount`, and a `mapped_fields` object holding date + payee.
fn tx_json(
    id: i64,
    account_id: i64,
    amount: &str,
    date: &str,
    payee: &str,
    booked: bool,
) -> String {
    format!(
        r#"{{"id":{id},"amount":"{amount}","currency":"DKK","booked":{booked},"financial_account_id":{account_id},"mapped_fields":{{"date":"{date}","payee":"{payee}","description":""}},"booking_date":"{date}"}}"#
    )
}

const ACCOUNTS: &str = r#"{"data":[{"id":1,"name":"Checking","display_name":null,"custom_name":null,"currency":"DKK","balance":{"cleared":1000.0,"available":1100.0}}]}"#;

#[test]
fn fetch_maps_accounts_and_filters_to_booked_transactions() {
    let txs = vec![
        tx_json(1, 1, "-42.50", "2024-03-20", "Coffee", true),
        tx_json(2, 1, "100.00", "2024-03-19", "Salary", true),
        tx_json(3, 1, "-5.00", "2024-03-18", "Pending", false),
    ];
    let base = spawn_mock(ACCOUNTS.to_string(), vec![page(&txs)]);

    let data = fetch_with_base(&base, "tok", None, &[]).unwrap();

    // Account balance comes verbatim from the `cleared` balance.
    assert_eq!(data.accounts.len(), 1);
    assert_eq!(data.accounts[0].name, "Checking");
    assert_eq!(data.accounts[0].balance, dec!(1000));
    assert_eq!(data.accounts[0].currency, "DKK");

    // Pending (booked=false) is excluded; the rest round-trip through the importer's type.
    let parsed: Vec<JsonTransaction> = serde_json::from_str(&data.transactions_json).unwrap();
    let txs: Vec<_> = parsed.into_iter().map(|j| j.into_transaction()).collect();
    assert_eq!(txs.len(), 2);

    let coffee = txs.iter().find(|t| t.id == "1").unwrap();
    assert_eq!(coffee.account_name, "Checking");
    assert_eq!(coffee.description, "Coffee");
    assert_eq!(coffee.date, "2024-03-20");
    assert_eq!(coffee.amount, dec!(-42.5));
    assert_eq!(coffee.currency, "DKK");
    // No bank category → empty, user categorizes in the TUI.
    assert_eq!(coffee.category_name, "");
    assert!(txs.iter().all(|t| t.id != "3"));
}

#[test]
fn fetch_paginates_until_a_short_page() {
    // A full page (== PAGE_SIZE) forces a second request; the short second page ends it.
    let full: Vec<String> = (0..PAGE_SIZE)
        .map(|i| tx_json(i as i64, 1, "-1.00", "2024-01-01", "X", true))
        .collect();
    let tail = vec![tx_json(999_999, 1, "-2.00", "2024-01-02", "Y", true)];
    let base = spawn_mock(ACCOUNTS.to_string(), vec![page(&full), page(&tail)]);

    let data = fetch_with_base(&base, "tok", None, &[]).unwrap();
    let parsed: Vec<JsonTransaction> = serde_json::from_str(&data.transactions_json).unwrap();
    assert_eq!(parsed.len(), PAGE_SIZE + 1);
}

#[test]
fn fetch_skips_transactions_without_a_date() {
    // No `mapped_fields`, `booking_date`, or `value_date` → no month → skipped.
    let no_date =
        r#"{"id":10,"amount":"-1.00","booked":true,"financial_account_id":1}"#.to_string();
    let base = spawn_mock(ACCOUNTS.to_string(), vec![page(&[no_date])]);

    let data = fetch_with_base(&base, "tok", None, &[]).unwrap();
    let parsed: Vec<JsonTransaction> = serde_json::from_str(&data.transactions_json).unwrap();
    assert!(parsed.is_empty());
}

#[test]
fn fetch_falls_back_to_account_currency_and_name_for_unknown_account() {
    // Unknown financial_account_id and no per-tx currency: account name is empty,
    // currency defaults to DKK.
    let tx = r#"{"id":11,"amount":"-3.00","booked":true,"financial_account_id":999,"mapped_fields":{"date":"2024-02-02","payee":"Mystery","description":""}}"#.to_string();
    let base = spawn_mock(ACCOUNTS.to_string(), vec![page(&[tx])]);

    let data = fetch_with_base(&base, "tok", None, &[]).unwrap();
    let parsed: Vec<JsonTransaction> = serde_json::from_str(&data.transactions_json).unwrap();
    let t = parsed.into_iter().next().unwrap().into_transaction();
    assert_eq!(t.account_name, "");
    assert_eq!(t.currency, "DKK");
    assert_eq!(t.description, "Mystery");
}

#[test]
fn fetch_respects_import_after_cutover() {
    // Cutover at 2024-03-19: only strictly-later transactions are imported, so
    // the pre-cutover overlap (already imported from the old source) is skipped.
    let txs = vec![
        tx_json(1, 1, "-42.50", "2024-03-20", "Coffee", true),
        tx_json(2, 1, "100.00", "2024-03-19", "Salary", true),
    ];
    let base = spawn_mock(ACCOUNTS.to_string(), vec![page(&txs)]);

    let data = fetch_with_base(&base, "tok", Some("2024-03-19"), &[]).unwrap();
    let parsed: Vec<JsonTransaction> = serde_json::from_str(&data.transactions_json).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].id.as_deref(), Some("1"));
}

#[test]
fn fetch_excludes_named_accounts() {
    let accounts = r#"{"data":[{"id":1,"name":"Checking","currency":"DKK","balance":{"cleared":1000.0,"available":0.0}},{"id":2,"name":"Budget","currency":"DKK","balance":{"cleared":500.0,"available":0.0}}]}"#;
    let txs = vec![
        tx_json(10, 1, "-1.00", "2024-03-20", "Keep", true),
        tx_json(20, 2, "-2.00", "2024-03-20", "Drop", true),
    ];
    let base = spawn_mock(accounts.to_string(), vec![page(&txs)]);

    let data = fetch_with_base(&base, "tok", None, &["Budget".to_string()]).unwrap();

    // The excluded account is dropped from the accounts list...
    assert_eq!(data.accounts.len(), 1);
    assert_eq!(data.accounts[0].name, "Checking");
    // ...and its transactions are not imported.
    let parsed: Vec<JsonTransaction> = serde_json::from_str(&data.transactions_json).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].account_name.as_deref(), Some("Checking"));
}
