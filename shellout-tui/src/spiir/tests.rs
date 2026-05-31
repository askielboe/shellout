//! Spiir client tests — CSRF extraction and end-to-end login+export flow.
//!
//! The CSRF tests mirror the three that lived at
//! `shellout-server/src/spiir/tests.rs`; the end-to-end tests are new in
//! Phase 3 — the relocated client now takes an injectable `base_url`,
//! so we can spin up a `tiny_http` mock and drive the full 3-request
//! sequence. The server-side flow stayed network-bound (a const URL)
//! and was untestable without refactoring.

use super::*;

// ---------------------------------------------------------------------------
// extract_csrf_token — ported from shellout-server/src/spiir/tests.rs
// ---------------------------------------------------------------------------

#[test]
fn extract_csrf_token_returns_value_from_form_input() {
    let html = r#"
            <html>
            <form>
                <input name="Email" type="text" />
                <input name="__RequestVerificationToken" type="hidden" value="abc123token" />
            </form>
            </html>
        "#;
    assert_eq!(extract_csrf_token(html), Ok("abc123token".to_string()));
}

#[test]
fn extract_csrf_token_errors_when_token_input_absent() {
    let html = r#"<html><body>No form here</body></html>"#;
    assert!(extract_csrf_token(html).is_err());
}

#[test]
fn extract_csrf_token_picks_token_input_amid_other_inputs() {
    let html = r#"
            <html>
            <form>
                <input name="other_token" type="hidden" value="wrong" />
                <input name="__RequestVerificationToken" type="hidden" value="correct" />
            </form>
            </html>
        "#;
    assert_eq!(extract_csrf_token(html), Ok("correct".to_string()));
}

// ---------------------------------------------------------------------------
// sync_spiir_with_base — full login + export flow, against a tiny_http mock
// ---------------------------------------------------------------------------

use std::thread;
use tiny_http::{Method, Response, Server};

fn login_html_with_token(token: &str) -> String {
    format!(
        r#"<html><form><input name="__RequestVerificationToken" type="hidden" value="{token}" /></form></html>"#
    )
}

/// Spins up a Spiir-shaped mock on an ephemeral port. The handler closure
/// services exactly `max_requests` requests then exits, releasing the
/// bound port. Returns the base URL the client should hit.
///
/// `max_requests` should match the number of HTTP calls the test exercises
/// (3 for a full happy-path flow, 2 if `sync_spiir_with_base` is expected
/// to bail before the export step).
fn spawn_mock(
    max_requests: usize,
    login_html: String,
    login_response_body: String,
    export_body: String,
) -> String {
    let server = Server::http("127.0.0.1:0").unwrap();
    let base_url = format!("http://{}", server.server_addr().to_ip().unwrap());

    thread::spawn(move || {
        for req in server.incoming_requests().take(max_requests) {
            let url = req.url().to_string();
            let method = req.method().clone();
            match (method, url.as_str()) {
                (Method::Get, "/log-ind") => {
                    let _ = req.respond(Response::from_string(login_html.clone()));
                }
                (Method::Post, "/log-ind") => {
                    let _ = req.respond(Response::from_string(login_response_body.clone()));
                }
                (Method::Get, "/Profile/ExportAllPostingsToJson") => {
                    let _ = req.respond(Response::from_string(export_body.clone()));
                }
                _ => {
                    let _ = req.respond(
                        Response::from_string("unexpected mock request").with_status_code(404),
                    );
                }
            }
        }
    });

    base_url
}

#[test]
fn sync_spiir_returns_json_on_successful_login_and_export() {
    let export = r#"[{"Id":"x","Date":"2025-01-01","Amount":-10,"Balance":100}]"#;
    let base = spawn_mock(
        3,
        login_html_with_token("csrf-abc"),
        // Body satisfies the success heuristic: contains "Log ud" and "Overblik".
        "Welcome — Log ud and Overblik panel.".to_string(),
        export.to_string(),
    );
    let result = sync_spiir_with_base(&base, "user", "pass").unwrap();
    assert_eq!(result, export);
}

#[test]
fn sync_spiir_returns_invalid_credentials_error_when_body_contains_capital_forkert() {
    // Source check is `body.contains("Forkert")` — capital F only.
    let base = spawn_mock(
        2,
        login_html_with_token("csrf"),
        "Forkert kodeord eller email".to_string(),
        String::new(),
    );
    let err = sync_spiir_with_base(&base, "user", "wrong").unwrap_err();
    assert!(
        err.contains("invalid credentials"),
        "expected 'invalid credentials' in error, got: {err}"
    );
}

#[test]
fn sync_spiir_returns_invalid_credentials_error_when_body_contains_lowercase_ugyldig() {
    // Source check is `body.contains("ugyldig")` — lowercase only.
    let base = spawn_mock(
        2,
        login_html_with_token("csrf"),
        "kodeord er ugyldig".to_string(),
        String::new(),
    );
    let err = sync_spiir_with_base(&base, "user", "wrong").unwrap_err();
    assert!(
        err.contains("invalid credentials"),
        "expected 'invalid credentials' in error, got: {err}"
    );
}

#[test]
fn sync_spiir_case_sensitivity_bug_capital_ugyldig_is_not_detected() {
    // Characterization: the existing source check is case-sensitive and
    // looks only for "Forkert" (capital) and "ugyldig" (lowercase). A
    // Spiir response that begins a sentence with capital "Ugyldig" (the
    // natural Danish form at sentence start) is NOT recognised as a
    // login failure and instead returns the generic "unexpected response"
    // error.
    //
    // This is a latent bug worth pinning so it surfaces visibly if either
    // the bug is fixed or Spiir starts capitalising its error messages.
    let base = spawn_mock(
        2,
        login_html_with_token("csrf"),
        "Ugyldig kodeord".to_string(),
        String::new(),
    );
    let err = sync_spiir_with_base(&base, "user", "wrong").unwrap_err();
    assert!(
        err.contains("unexpected response"),
        "expected 'unexpected response' (case-sensitivity bug), got: {err}"
    );
}

#[test]
fn sync_spiir_returns_unexpected_response_when_success_markers_absent() {
    let base = spawn_mock(
        2,
        login_html_with_token("csrf"),
        // Body lacks all three markers: 'overblik' in URL, 'Log ud' / 'Overblik' in body.
        "Some unrelated page contents.".to_string(),
        String::new(),
    );
    let err = sync_spiir_with_base(&base, "user", "pass").unwrap_err();
    assert!(
        err.contains("unexpected response"),
        "expected 'unexpected response' in error, got: {err}"
    );
}

#[test]
fn sync_spiir_returns_error_when_export_response_is_not_json_array() {
    let base = spawn_mock(
        3,
        login_html_with_token("csrf"),
        "Log ud Overblik".to_string(),
        "<html>not json</html>".to_string(),
    );
    let err = sync_spiir_with_base(&base, "user", "pass").unwrap_err();
    assert!(
        err.contains("valid JSON"),
        "expected 'valid JSON' in error, got: {err}"
    );
}

#[test]
fn sync_spiir_errors_when_login_page_lacks_csrf_token() {
    let base = spawn_mock(
        1,
        "<html><body>broken login page, no token</body></html>".to_string(),
        String::new(),
        String::new(),
    );
    let err = sync_spiir_with_base(&base, "user", "pass").unwrap_err();
    assert!(
        err.contains("CSRF token not found"),
        "expected CSRF error, got: {err}"
    );
}
