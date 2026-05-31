//! Synci client tests — accounts/transactions mapping, pagination, and the
//! booked-only filter, driven against a `tiny_http` mock so the full fetch
//! flow runs without hitting the real API.

use super::*;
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

fn tx_json(
    id: &str,
    account_id: &str,
    amount: f64,
    date: &str,
    payee: &str,
    booked: bool,
) -> String {
    format!(
        r#"{{"id":"{id}","amount":{amount},"currency":"DKK","booked":{booked},"bank_account_id":"{account_id}","generated":{{"date":"{date}","payee":"{payee}"}},"booking_date":"{date}"}}"#
    )
}

const ACCOUNTS: &str = r#"{"data":[{"id":"acc_1","display_name":"Checking","currency":"DKK","balance":{"cleared":1000.0,"available":1100.0}}]}"#;

#[test]
fn fetch_maps_accounts_and_filters_to_booked_transactions() {
    let txs = vec![
        tx_json("t1", "acc_1", -42.5, "2024-03-20", "Coffee", true),
        tx_json("t2", "acc_1", 100.0, "2024-03-19", "Salary", true),
        tx_json("t3", "acc_1", -5.0, "2024-03-18", "Pending", false),
    ];
    let base = spawn_mock(ACCOUNTS.to_string(), vec![page(&txs)]);

    let data = fetch_with_base(&base, "tok", None).unwrap();

    // Account balance comes verbatim from the `cleared` balance.
    assert_eq!(data.accounts.len(), 1);
    assert_eq!(data.accounts[0].name, "Checking");
    assert_eq!(data.accounts[0].balance, rust_decimal_macros::dec!(1000));
    assert_eq!(data.accounts[0].currency, "DKK");

    // Pending (booked=false) is excluded; the rest round-trip through the importer's type.
    let parsed: Vec<JsonTransaction> = serde_json::from_str(&data.transactions_json).unwrap();
    let txs: Vec<_> = parsed.into_iter().map(|j| j.into_transaction()).collect();
    assert_eq!(txs.len(), 2);

    let coffee = txs.iter().find(|t| t.id == "t1").unwrap();
    assert_eq!(coffee.account_name, "Checking");
    assert_eq!(coffee.description, "Coffee");
    assert_eq!(coffee.date, "2024-03-20");
    assert_eq!(coffee.amount, rust_decimal_macros::dec!(-42.5));
    assert_eq!(coffee.currency, "DKK");
    // No bank category → empty, user categorizes in the TUI.
    assert_eq!(coffee.category_name, "");
    assert!(txs.iter().all(|t| t.id != "t3"));
}

#[test]
fn fetch_paginates_until_a_short_page() {
    // A full page (== PAGE_SIZE) forces a second request; the short second page ends it.
    let full: Vec<String> = (0..PAGE_SIZE)
        .map(|i| tx_json(&format!("p{i}"), "acc_1", -1.0, "2024-01-01", "X", true))
        .collect();
    let tail = vec![tx_json("last", "acc_1", -2.0, "2024-01-02", "Y", true)];
    let base = spawn_mock(ACCOUNTS.to_string(), vec![page(&full), page(&tail)]);

    let data = fetch_with_base(&base, "tok", None).unwrap();
    let parsed: Vec<JsonTransaction> = serde_json::from_str(&data.transactions_json).unwrap();
    assert_eq!(parsed.len(), PAGE_SIZE + 1);
}

#[test]
fn fetch_skips_transactions_without_a_date() {
    // No `generated` and no `booking_date` → no month to place it in → skipped.
    let no_date =
        r#"{"id":"nd","amount":-1.0,"booked":true,"bank_account_id":"acc_1"}"#.to_string();
    let base = spawn_mock(ACCOUNTS.to_string(), vec![page(&[no_date])]);

    let data = fetch_with_base(&base, "tok", None).unwrap();
    let parsed: Vec<JsonTransaction> = serde_json::from_str(&data.transactions_json).unwrap();
    assert!(parsed.is_empty());
}

#[test]
fn fetch_falls_back_to_account_currency_and_name_for_unknown_account() {
    // Transaction with no currency and an unknown account id: currency falls
    // back to DKK, account name is empty (unknown id).
    let tx = r#"{"id":"u","amount":-3.0,"booked":true,"bank_account_id":"ghost","generated":{"date":"2024-02-02","payee":"Mystery"}}"#.to_string();
    let base = spawn_mock(ACCOUNTS.to_string(), vec![page(&[tx])]);

    let data = fetch_with_base(&base, "tok", None).unwrap();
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
        tx_json("t1", "acc_1", -42.5, "2024-03-20", "Coffee", true),
        tx_json("t2", "acc_1", 100.0, "2024-03-19", "Salary", true),
    ];
    let base = spawn_mock(ACCOUNTS.to_string(), vec![page(&txs)]);

    let data = fetch_with_base(&base, "tok", Some("2024-03-19")).unwrap();
    let parsed: Vec<JsonTransaction> = serde_json::from_str(&data.transactions_json).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].id.as_deref(), Some("t1"));
}
