use axum::http::HeaderName;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum_test::TestServer;
use serde_json::json;
use tempfile::NamedTempFile;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use shellout_core::db;

fn setup() -> (TestServer, NamedTempFile) {
    let tmp = NamedTempFile::new().unwrap();
    let db_path = tmp.path().to_str().unwrap();
    let api_key = "test-key";

    let state = shellout_server::state::AppState::new(db_path, api_key).unwrap();
    let router = shellout_server::routes::api_router(state);
    let server = TestServer::new(router);
    (server, tmp)
}

fn auth() -> (HeaderName, HeaderValue) {
    (
        HeaderName::from_static("authorization"),
        HeaderValue::from_static("Bearer test-key"),
    )
}

/// Import transactions via the API, returning the response value.
async fn import_via_api(
    server: &TestServer,
    transactions: &serde_json::Value,
) -> serde_json::Value {
    let (k, v) = auth();
    let res = server
        .post("/api/v1/transactions/import")
        .add_header(k, v)
        .text(&transactions.to_string())
        .await;
    res.assert_status_ok();
    res.json()
}

/// Import standard test fixtures: 3 transactions across 2 accounts.
async fn import_fixtures(server: &TestServer) {
    let txns = json!([
        {
            "Id": "tx1",
            "AccountName": "Bank",
            "Date": "2025-01-15",
            "Description": "Coffee Shop",
            "CategoryName": "Food",
            "Amount": -45.0,
            "Balance": 1000.0,
            "Currency": "DKK"
        },
        {
            "Id": "tx2",
            "AccountName": "Bank",
            "Date": "2025-01-16",
            "Description": "Grocery Store",
            "CategoryName": "Food",
            "Amount": -120.0,
            "Balance": 880.0,
            "Currency": "DKK"
        },
        {
            "Id": "tx3",
            "AccountName": "Savings",
            "Date": "2025-01-20",
            "Description": "Salary",
            "CategoryName": "Income",
            "Amount": 25000.0,
            "Balance": 50000.0,
            "Currency": "DKK"
        }
    ]);
    import_via_api(server, &txns).await;
}

// =======================================================================
// Health
// =======================================================================

#[tokio::test]
async fn health_returns_200_without_auth() {
    let (server, _tmp) = setup();
    let res = server.get("/health").await;
    res.assert_status_ok();
    res.assert_text("ok");
}

#[tokio::test]
async fn health_ignores_auth_header() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server.get("/health").add_header(k, v).await;
    res.assert_status_ok();
    res.assert_text("ok");
}

// =======================================================================
// Auth
// =======================================================================

#[tokio::test]
async fn auth_missing_header() {
    let (server, _tmp) = setup();
    let res = server.get("/api/v1/transactions").await;
    res.assert_status_unauthorized();
}

#[tokio::test]
async fn auth_wrong_token() {
    let (server, _tmp) = setup();
    let res = server
        .get("/api/v1/transactions")
        .add_header(
            HeaderName::from_static("authorization"),
            HeaderValue::from_static("Bearer wrong-key"),
        )
        .await;
    res.assert_status_unauthorized();
}

#[tokio::test]
async fn auth_empty_bearer() {
    let (server, _tmp) = setup();
    let res = server
        .get("/api/v1/transactions")
        .add_header(
            HeaderName::from_static("authorization"),
            HeaderValue::from_static("Bearer "),
        )
        .await;
    res.assert_status_unauthorized();
}

#[tokio::test]
async fn auth_no_bearer_prefix() {
    let (server, _tmp) = setup();
    let res = server
        .get("/api/v1/transactions")
        .add_header(
            HeaderName::from_static("authorization"),
            HeaderValue::from_static("test-key"),
        )
        .await;
    res.assert_status_unauthorized();
}

#[tokio::test]
async fn auth_basic_instead_of_bearer() {
    let (server, _tmp) = setup();
    let res = server
        .get("/api/v1/transactions")
        .add_header(
            HeaderName::from_static("authorization"),
            HeaderValue::from_static("Basic dGVzdC1rZXk="),
        )
        .await;
    res.assert_status_unauthorized();
}

#[tokio::test]
async fn auth_correct_token() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server.get("/api/v1/transactions").add_header(k, v).await;
    res.assert_status_ok();
}

#[tokio::test]
async fn auth_required_on_all_api_routes() {
    let (server, _tmp) = setup();

    // Sample each route group without auth
    let routes = vec![
        ("GET", "/api/v1/transactions"),
        ("GET", "/api/v1/budgets"),
        ("GET", "/api/v1/categories"),
        ("GET", "/api/v1/schedules"),
        ("GET", "/api/v1/targets"),
        ("GET", "/api/v1/accounts"),
        ("GET", "/api/v1/settings"),
        ("GET", "/api/v1/budget-view/2025-01"),
    ];

    for (method, path) in routes {
        let res = match method {
            "GET" => server.get(path).await,
            _ => unreachable!(),
        };
        assert_eq!(
            res.status_code(),
            StatusCode::UNAUTHORIZED,
            "{} {} should require auth",
            method,
            path
        );
    }
}

// =======================================================================
// Transactions — Import
// =======================================================================

#[tokio::test]
async fn import_returns_counts() {
    let (server, _tmp) = setup();
    let result = import_via_api(
        &server,
        &json!([{
            "Id": "tx1",
            "Date": "2025-01-01",
            "Description": "Test",
            "Amount": -10.0,
            "Balance": 100.0,
            "Currency": "DKK"
        }]),
    )
    .await;
    assert_eq!(result["imported"], 1);
    assert_eq!(result["skipped"], 0);
}

#[tokio::test]
async fn import_idempotent_skips_duplicates() {
    let (server, _tmp) = setup();
    let txn = json!([{
        "Id": "dup1",
        "Date": "2025-01-01",
        "Description": "Test",
        "Amount": -10.0,
        "Balance": 100.0,
        "Currency": "DKK"
    }]);

    let r1 = import_via_api(&server, &txn).await;
    assert_eq!(r1["imported"], 1);

    let r2 = import_via_api(&server, &txn).await;
    assert_eq!(r2["imported"], 0);
    assert_eq!(r2["skipped"], 1);
}

#[tokio::test]
async fn import_empty_array() {
    let (server, _tmp) = setup();
    let result = import_via_api(&server, &json!([])).await;
    assert_eq!(result["imported"], 0);
    assert_eq!(result["skipped"], 0);
}

#[tokio::test]
async fn import_invalid_json_returns_error() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server
        .post("/api/v1/transactions/import")
        .add_header(k, v)
        .text("not valid json")
        .await;
    res.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    let body: serde_json::Value = res.json();
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("Failed to parse JSON")
    );
}

#[tokio::test]
async fn import_with_optional_fields_missing() {
    let (server, _tmp) = setup();
    // Minimal transaction — no Id, AccountName, Description, CategoryName, Currency
    let result = import_via_api(
        &server,
        &json!([{
            "Date": "2025-03-01",
            "Amount": -50.0,
            "Balance": 200.0
        }]),
    )
    .await;
    assert_eq!(result["imported"], 1);

    // Verify defaults were applied
    let (k, v) = auth();
    let res = server.get("/api/v1/transactions").add_header(k, v).await;
    let txns: Vec<serde_json::Value> = res.json();
    assert_eq!(txns.len(), 1);
    let tx = &txns[0];
    assert!(tx["id"].as_str().unwrap().starts_with("gen_"));
    assert_eq!(tx["account_name"], "");
    assert_eq!(tx["description"], "");
    assert_eq!(tx["category_name"], "");
    assert_eq!(tx["currency"], "DKK");
}

#[tokio::test]
async fn import_many_transactions() {
    let (server, _tmp) = setup();
    let txns: Vec<serde_json::Value> = (0..100)
        .map(|i| {
            json!({
                "Id": format!("tx{}", i),
                "Date": "2025-01-01",
                "Description": format!("Transaction {}", i),
                "Amount": -(i as f64),
                "Balance": 10000.0 - (i as f64),
                "Currency": "DKK"
            })
        })
        .collect();
    let result = import_via_api(&server, &serde_json::Value::Array(txns)).await;
    assert_eq!(result["imported"], 100);
}

// =======================================================================
// Transactions — List & Get
// =======================================================================

#[tokio::test]
async fn list_transactions_empty() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server.get("/api/v1/transactions").add_header(k, v).await;
    res.assert_status_ok();
    let txns: Vec<serde_json::Value> = res.json();
    assert!(txns.is_empty());
}

#[tokio::test]
async fn list_transactions_returns_all_fields() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server.get("/api/v1/transactions").add_header(k, v).await;
    let txns: Vec<serde_json::Value> = res.json();
    assert_eq!(txns.len(), 3);

    // Find tx1 and verify all fields
    let tx = txns.iter().find(|t| t["id"] == "tx1").unwrap();
    assert_eq!(tx["account_name"], "Bank");
    assert_eq!(tx["date"], "2025-01-15");
    assert_eq!(tx["description"], "Coffee Shop");
    assert_eq!(tx["category_name"], "Food");
    assert!(tx["user_category"].is_null());
    assert_eq!(tx["amount"], "-45");
    assert_eq!(tx["balance"], "1000");
    assert_eq!(tx["currency"], "DKK");
    assert_eq!(tx["cleared"], false);
    assert_eq!(tx["next_month"], false);
}

#[tokio::test]
async fn get_transaction_found() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server
        .get("/api/v1/transactions/tx2")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
    let tx: serde_json::Value = res.json();
    assert_eq!(tx["id"], "tx2");
    assert_eq!(tx["description"], "Grocery Store");
}

#[tokio::test]
async fn get_transaction_not_found() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server
        .get("/api/v1/transactions/nonexistent")
        .add_header(k, v)
        .await;
    res.assert_status(StatusCode::NOT_FOUND);
    let body: serde_json::Value = res.json();
    assert!(body["error"].as_str().unwrap().contains("not found"));
}

// =======================================================================
// Transactions — Update category
// =======================================================================

#[tokio::test]
async fn update_category_sets_user_category_and_cleared() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "Dining" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx["user_category"], "Dining");
    assert_eq!(tx["cleared"], true);
}

#[tokio::test]
async fn update_category_can_overwrite() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // First assignment
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "Dining" }))
        .await
        .assert_status_ok();

    // Overwrite with new category
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "Restaurants" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx["user_category"], "Restaurants");
}

#[tokio::test]
async fn update_category_missing_body() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .await;
    // No Content-Type header → 415 Unsupported Media Type (Axum rejects before JSON parsing)
    res.assert_status(StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

// =======================================================================
// Transactions — Update cleared
// =======================================================================

#[tokio::test]
async fn update_cleared_toggle() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Set cleared = true
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/cleared")
        .add_header(k, v)
        .json(&json!({ "cleared": true }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx["cleared"], true);

    // Set cleared = false
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/cleared")
        .add_header(k, v)
        .json(&json!({ "cleared": false }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx["cleared"], false);
}

// =======================================================================
// Transactions — Update next_month
// =======================================================================

#[tokio::test]
async fn update_next_month_toggle() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/next-month")
        .add_header(k, v)
        .json(&json!({ "next_month": true }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx["next_month"], true);

    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/next-month")
        .add_header(k, v)
        .json(&json!({ "next_month": false }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx["next_month"], false);
}

// =======================================================================
// Transactions — Bulk operations
// =======================================================================

#[tokio::test]
async fn bulk_category_update() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    server
        .post("/api/v1/transactions/bulk/category")
        .add_header(k, v)
        .json(&json!({ "ids": ["tx1", "tx2"], "category": "Groceries" }))
        .await
        .assert_status_ok();

    // Verify both updated
    let (k, v) = auth();
    let tx1: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx1["user_category"], "Groceries");

    let (k, v) = auth();
    let tx2: serde_json::Value = server
        .get("/api/v1/transactions/tx2")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx2["user_category"], "Groceries");
}

#[tokio::test]
async fn bulk_category_empty_ids() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server
        .post("/api/v1/transactions/bulk/category")
        .add_header(k, v)
        .json(&json!({ "ids": [], "category": "Test" }))
        .await;
    res.assert_status_ok();
}

#[tokio::test]
async fn bulk_cleared_update() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    server
        .post("/api/v1/transactions/bulk/cleared")
        .add_header(k, v)
        .json(&json!({ "ids": ["tx1", "tx2", "tx3"], "cleared": true }))
        .await
        .assert_status_ok();

    // Verify all cleared
    let (k, v) = auth();
    let txns: Vec<serde_json::Value> = server
        .get("/api/v1/transactions")
        .add_header(k, v)
        .await
        .json();
    for tx in &txns {
        assert_eq!(tx["cleared"], true, "tx {} should be cleared", tx["id"]);
    }

    // Unset all
    let (k, v) = auth();
    server
        .post("/api/v1/transactions/bulk/cleared")
        .add_header(k, v)
        .json(&json!({ "ids": ["tx1", "tx2", "tx3"], "cleared": false }))
        .await
        .assert_status_ok();
}

#[tokio::test]
async fn bulk_next_month_update() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    server
        .post("/api/v1/transactions/bulk/next-month")
        .add_header(k, v)
        .json(&json!({ "ids": ["tx1", "tx2"], "next_month": true }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let tx1: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx1["next_month"], true);

    let (k, v) = auth();
    let tx3: serde_json::Value = server
        .get("/api/v1/transactions/tx3")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx3["next_month"], false);
}

// =======================================================================
// Transactions — Rename payee
// =======================================================================

#[tokio::test]
async fn rename_payee_returns_affected_ids() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server
        .post("/api/v1/transactions/rename-payee")
        .add_header(k, v)
        .json(&json!({ "old_payee": "Coffee Shop", "new_payee": "Best Coffee" }))
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    assert_eq!(body["ok"], true);
    let affected = body["affected_ids"].as_array().unwrap();
    assert!(affected.contains(&json!("tx1")));

    // Verify renamed
    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx["description"], "Best Coffee");
}

#[tokio::test]
async fn rename_payee_no_match() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server
        .post("/api/v1/transactions/rename-payee")
        .add_header(k, v)
        .json(&json!({ "old_payee": "Nonexistent", "new_payee": "Whatever" }))
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    assert!(body["affected_ids"].as_array().unwrap().is_empty());
}

// =======================================================================
// Budgets — CRUD
// =======================================================================

#[tokio::test]
async fn budgets_list_empty() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server.get("/api/v1/budgets").add_header(k, v).await;
    res.assert_status_ok();
    let budgets: serde_json::Value = res.json();
    assert!(budgets.as_object().unwrap().is_empty());
}

#[tokio::test]
async fn budget_save_and_retrieve() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "500.00" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();
    assert_eq!(budgets["2025-01"]["Food"], "500");
}

#[tokio::test]
async fn budget_save_overwrite() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "500" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "750.50" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();
    assert_eq!(budgets["2025-01"]["Food"], "750.5");
}

#[tokio::test]
async fn budget_delete() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "500" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .delete("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();
    assert!(budgets.as_object().unwrap().is_empty());
}

#[tokio::test]
async fn budget_delete_nonexistent_is_ok() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .delete("/api/v1/budgets/NoSuch/2099-12")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
}

#[tokio::test]
async fn budget_invalid_amount() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "not-a-number" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(body["error"].as_str().unwrap().contains("Invalid amount"));
}

#[tokio::test]
async fn budget_multiple_categories_and_months() {
    let (server, _tmp) = setup();

    for (cat, month, amt) in [
        ("Food", "2025-01", "500"),
        ("Food", "2025-02", "600"),
        ("Transport", "2025-01", "200"),
    ] {
        let (k, v) = auth();
        server
            .put(&format!("/api/v1/budgets/{}/{}", cat, month))
            .add_header(k, v)
            .json(&json!({ "amount": amt }))
            .await
            .assert_status_ok();
    }

    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();

    assert_eq!(budgets["2025-01"]["Food"], "500");
    assert_eq!(budgets["2025-02"]["Food"], "600");
    assert_eq!(budgets["2025-01"]["Transport"], "200");
}

// =======================================================================
// Budgets — Bulk
// =======================================================================

#[tokio::test]
async fn budget_bulk_save_and_verify() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/budgets/bulk")
        .add_header(k, v)
        .json(&json!({
            "budgets": [
                { "category": "Food", "month": "2025-01", "amount": "500" },
                { "category": "Transport", "month": "2025-01", "amount": "200" },
                { "category": "Entertainment", "month": "2025-02", "amount": "300" }
            ]
        }))
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    assert_eq!(body["count"], 3);

    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();
    assert_eq!(budgets["2025-01"]["Food"], "500");
    assert_eq!(budgets["2025-01"]["Transport"], "200");
    assert_eq!(budgets["2025-02"]["Entertainment"], "300");
}

#[tokio::test]
async fn budget_bulk_empty_list() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/budgets/bulk")
        .add_header(k, v)
        .json(&json!({ "budgets": [] }))
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    assert_eq!(body["count"], 0);
}

#[tokio::test]
async fn budget_bulk_invalid_amount_fails_all() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/budgets/bulk")
        .add_header(k, v)
        .json(&json!({
            "budgets": [
                { "category": "Food", "month": "2025-01", "amount": "500" },
                { "category": "Transport", "month": "2025-01", "amount": "bad" }
            ]
        }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

// =======================================================================
// Budget View
// =======================================================================

#[tokio::test]
async fn budget_view_empty_db() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .get("/api/v1/budget-view/2025-01")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
    let data: serde_json::Value = res.json();
    assert!(data["category_sums"].as_array().unwrap().is_empty());
    assert!(data["category_order"].as_array().unwrap().is_empty());
    assert!(data["transactions"].as_array().unwrap().is_empty());
    assert!(data["budget_start_date"].is_null());
}

#[tokio::test]
async fn budget_view_with_data() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Save a budget for Food
    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "500" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let res = server
        .get("/api/v1/budget-view/2025-01")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
    let data: serde_json::Value = res.json();
    assert!(!data["category_sums"].as_array().unwrap().is_empty());
    assert!(!data["transactions"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn budget_view_respects_budget_start_date() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Set start date after all fixtures
    let (k, v) = auth();
    server
        .put("/api/v1/settings/budget_start_date")
        .add_header(k, v)
        .json(&json!({ "value": "2025-06-01" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let data: serde_json::Value = server
        .get("/api/v1/budget-view/2025-01")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(data["budget_start_date"], "2025-06-01");
}

// =======================================================================
// Schedules — CRUD
// =======================================================================

fn make_schedule(id: &str, desc: &str, amount: &str) -> serde_json::Value {
    json!({
        "id": id,
        "description": desc,
        "category": "Bills",
        "amount": amount,
        "currency": "DKK",
        "recurrence": { "Monthly": 1 },
        "next_date": "2025-02-01",
        "created_at": "2025-01-01"
    })
}

#[tokio::test]
async fn schedules_list_empty() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server.get("/api/v1/schedules").add_header(k, v).await;
    res.assert_status_ok();
    let schedules: Vec<serde_json::Value> = res.json();
    assert!(schedules.is_empty());
}

#[tokio::test]
async fn schedule_create_list_update_delete() {
    let (server, _tmp) = setup();

    // Create
    let (k, v) = auth();
    server
        .post("/api/v1/schedules")
        .add_header(k, v)
        .json(&make_schedule("s1", "Netflix", "-129"))
        .await
        .assert_status_ok();

    // List
    let (k, v) = auth();
    let schedules: Vec<serde_json::Value> = server
        .get("/api/v1/schedules")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(schedules.len(), 1);
    assert_eq!(schedules[0]["description"], "Netflix");
    assert_eq!(schedules[0]["amount"], "-129");

    // Update
    let (k, v) = auth();
    server
        .put("/api/v1/schedules/s1")
        .add_header(k, v)
        .json(&make_schedule("s1", "Netflix Premium", "-189"))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let schedules: Vec<serde_json::Value> = server
        .get("/api/v1/schedules")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(schedules[0]["description"], "Netflix Premium");
    assert_eq!(schedules[0]["amount"], "-189");

    // Delete
    let (k, v) = auth();
    server
        .delete("/api/v1/schedules/s1")
        .add_header(k, v)
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let schedules: Vec<serde_json::Value> = server
        .get("/api/v1/schedules")
        .add_header(k, v)
        .await
        .json();
    assert!(schedules.is_empty());
}

#[tokio::test]
async fn schedule_all_recurrence_types() {
    let (server, _tmp) = setup();

    let recurrences = vec![
        ("s1", json!("Once")),
        ("s2", json!("Weekly")),
        ("s3", json!("Biweekly")),
        ("s4", json!({ "Monthly": 15 })),
        ("s5", json!("MonthlyLast")),
        ("s6", json!("Bimonthly")),
        ("s7", json!("Quarterly")),
        ("s8", json!("Semiannual")),
        ("s9", json!("Yearly")),
    ];

    for (id, recurrence) in &recurrences {
        let schedule = json!({
            "id": id,
            "description": format!("Schedule {}", id),
            "category": "Bills",
            "amount": "-100",
            "currency": "DKK",
            "recurrence": recurrence,
            "next_date": "2025-02-01",
            "created_at": "2025-01-01"
        });

        let (k, v) = auth();
        server
            .post("/api/v1/schedules")
            .add_header(k, v)
            .json(&schedule)
            .await
            .assert_status_ok();
    }

    let (k, v) = auth();
    let schedules: Vec<serde_json::Value> = server
        .get("/api/v1/schedules")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(schedules.len(), 9);
}

#[tokio::test]
async fn schedule_match_transaction() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    server
        .post("/api/v1/schedules")
        .add_header(k, v)
        .json(&make_schedule("s1", "Coffee", "-45"))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .post("/api/v1/schedules/s1/match/tx1")
        .add_header(k, v)
        .await
        .assert_status_ok();
}

#[tokio::test]
async fn schedule_rename_payee() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .post("/api/v1/schedules")
        .add_header(k, v)
        .json(&make_schedule("s1", "Old Name", "-100"))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/schedules/rename-payee")
        .add_header(k, v)
        .json(&json!({ "old_payee": "Old Name", "new_payee": "New Name" }))
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    assert!(
        body["affected_ids"]
            .as_array()
            .unwrap()
            .contains(&json!("s1"))
    );

    let (k, v) = auth();
    let schedules: Vec<serde_json::Value> = server
        .get("/api/v1/schedules")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(schedules[0]["description"], "New Name");
}

#[tokio::test]
async fn schedule_suggestions_empty() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .get("/api/v1/schedules/suggestions")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
    let data: serde_json::Value = res.json();
    assert!(data["suggestions"].as_array().unwrap().is_empty());
    assert!(data["ignored"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn schedule_ignore_suggestion() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .post("/api/v1/schedules/suggestions/some-suggestion-id/ignore")
        .add_header(k, v)
        .await
        .assert_status_ok();
}

#[tokio::test]
async fn schedule_invalid_body() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/schedules")
        .add_header(k, v)
        .json(&json!({ "not": "a schedule" }))
        .await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

// =======================================================================
// Targets — CRUD
// =======================================================================

fn make_target(id: &str, category: &str, amount: &str) -> serde_json::Value {
    json!({
        "id": id,
        "category_name": category,
        "target_amount": amount,
        "target_date": "2025-12",
        "saved_amount": "0",
        "created_at": "2025-01-01",
        "recurrence": null
    })
}

#[tokio::test]
async fn targets_list_empty() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let targets: Vec<serde_json::Value> =
        server.get("/api/v1/targets").add_header(k, v).await.json();
    assert!(targets.is_empty());
}

#[tokio::test]
async fn target_create_and_retrieve() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .post("/api/v1/targets")
        .add_header(k, v)
        .json(&make_target("t1", "Vacation", "10000"))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let targets: Vec<serde_json::Value> =
        server.get("/api/v1/targets").add_header(k, v).await.json();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0]["id"], "t1");
    assert_eq!(targets[0]["category_name"], "Vacation");
    assert_eq!(targets[0]["target_amount"], "10000");
    assert_eq!(targets[0]["target_date"], "2025-12");
    assert!(targets[0]["recurrence"].is_null());
}

#[tokio::test]
async fn target_update() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .post("/api/v1/targets")
        .add_header(k, v)
        .json(&make_target("t1", "Vacation", "10000"))
        .await
        .assert_status_ok();

    let updated = json!({
        "id": "t1",
        "category_name": "Vacation",
        "target_amount": "15000",
        "target_date": "2026-06",
        "saved_amount": "2000",
        "created_at": "2025-01-01",
        "recurrence": null
    });

    let (k, v) = auth();
    server
        .put("/api/v1/targets/t1")
        .add_header(k, v)
        .json(&updated)
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let targets: Vec<serde_json::Value> =
        server.get("/api/v1/targets").add_header(k, v).await.json();
    assert_eq!(targets[0]["target_amount"], "15000");
    assert_eq!(targets[0]["target_date"], "2026-06");
}

#[tokio::test]
async fn target_delete() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .post("/api/v1/targets")
        .add_header(k, v)
        .json(&make_target("t1", "Vacation", "10000"))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .delete("/api/v1/targets/t1")
        .add_header(k, v)
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let targets: Vec<serde_json::Value> =
        server.get("/api/v1/targets").add_header(k, v).await.json();
    assert!(targets.is_empty());
}

#[tokio::test]
async fn target_with_recurrence() {
    let (server, _tmp) = setup();

    let target = json!({
        "id": "t1",
        "category_name": "Insurance",
        "target_amount": "3600",
        "target_date": "2025-12",
        "saved_amount": "0",
        "created_at": "2025-01-01",
        "recurrence": "Yearly"
    });

    let (k, v) = auth();
    server
        .post("/api/v1/targets")
        .add_header(k, v)
        .json(&target)
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let targets: Vec<serde_json::Value> =
        server.get("/api/v1/targets").add_header(k, v).await.json();
    assert_eq!(targets[0]["recurrence"], "Yearly");
}

#[tokio::test]
async fn target_multiple() {
    let (server, _tmp) = setup();

    for (id, cat) in [("t1", "Vacation"), ("t2", "Emergency"), ("t3", "Car")] {
        let (k, v) = auth();
        server
            .post("/api/v1/targets")
            .add_header(k, v)
            .json(&make_target(id, cat, "5000"))
            .await
            .assert_status_ok();
    }

    let (k, v) = auth();
    let targets: Vec<serde_json::Value> =
        server.get("/api/v1/targets").add_header(k, v).await.json();
    assert_eq!(targets.len(), 3);
}

// =======================================================================
// Categories
// =======================================================================

#[tokio::test]
async fn categories_list_empty() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server.get("/api/v1/categories").add_header(k, v).await;
    res.assert_status_ok();
    let cats: serde_json::Value = res.json();
    assert!(cats["categories"].as_array().unwrap().is_empty());
    assert!(cats["hidden"].as_array().unwrap().is_empty());
    assert!(cats["ignored"].as_array().unwrap().is_empty());
    assert!(cats["inflow"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn categories_appear_after_assignment() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Assign a user_category
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "Dining" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let cats: serde_json::Value = server
        .get("/api/v1/categories")
        .add_header(k, v)
        .await
        .json();
    assert!(
        cats["categories"]
            .as_array()
            .unwrap()
            .contains(&json!("Dining"))
    );
}

#[tokio::test]
async fn category_hidden_toggle_on_off() {
    let (server, _tmp) = setup();

    // Enable hidden
    let (k, v) = auth();
    server
        .patch("/api/v1/categories/TestCat/hidden")
        .add_header(k, v)
        .json(&json!({ "enabled": true }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let cats: serde_json::Value = server
        .get("/api/v1/categories")
        .add_header(k, v)
        .await
        .json();
    assert!(
        cats["hidden"]
            .as_array()
            .unwrap()
            .contains(&json!("TestCat"))
    );

    // Disable hidden
    let (k, v) = auth();
    server
        .patch("/api/v1/categories/TestCat/hidden")
        .add_header(k, v)
        .json(&json!({ "enabled": false }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let cats: serde_json::Value = server
        .get("/api/v1/categories")
        .add_header(k, v)
        .await
        .json();
    assert!(
        !cats["hidden"]
            .as_array()
            .unwrap()
            .contains(&json!("TestCat"))
    );
}

#[tokio::test]
async fn category_ignored_toggle_on_off() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .patch("/api/v1/categories/TestCat/ignored")
        .add_header(k, v)
        .json(&json!({ "enabled": true }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let cats: serde_json::Value = server
        .get("/api/v1/categories")
        .add_header(k, v)
        .await
        .json();
    assert!(
        cats["ignored"]
            .as_array()
            .unwrap()
            .contains(&json!("TestCat"))
    );

    let (k, v) = auth();
    server
        .patch("/api/v1/categories/TestCat/ignored")
        .add_header(k, v)
        .json(&json!({ "enabled": false }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let cats: serde_json::Value = server
        .get("/api/v1/categories")
        .add_header(k, v)
        .await
        .json();
    assert!(
        !cats["ignored"]
            .as_array()
            .unwrap()
            .contains(&json!("TestCat"))
    );
}

#[tokio::test]
async fn category_inflow_toggle_on_off() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .patch("/api/v1/categories/Income/inflow")
        .add_header(k, v)
        .json(&json!({ "enabled": true }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let cats: serde_json::Value = server
        .get("/api/v1/categories")
        .add_header(k, v)
        .await
        .json();
    assert!(
        cats["inflow"]
            .as_array()
            .unwrap()
            .contains(&json!("Income"))
    );

    let (k, v) = auth();
    server
        .patch("/api/v1/categories/Income/inflow")
        .add_header(k, v)
        .json(&json!({ "enabled": false }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let cats: serde_json::Value = server
        .get("/api/v1/categories")
        .add_header(k, v)
        .await
        .json();
    assert!(
        !cats["inflow"]
            .as_array()
            .unwrap()
            .contains(&json!("Income"))
    );
}

#[tokio::test]
async fn category_rename() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Assign category first
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "OldName" }))
        .await
        .assert_status_ok();

    // Rename
    let (k, v) = auth();
    let res = server
        .post("/api/v1/categories/rename")
        .add_header(k, v)
        .json(&json!({ "old_name": "OldName", "new_name": "NewName" }))
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    assert!(
        body["affected_ids"]
            .as_array()
            .unwrap()
            .contains(&json!("tx1"))
    );

    // Verify renamed
    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx["user_category"], "NewName");
}

#[tokio::test]
async fn category_reassign() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Assign categories
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "OldCat" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx2/category")
        .add_header(k, v)
        .json(&json!({ "category": "OldCat" }))
        .await
        .assert_status_ok();

    // Reassign
    let (k, v) = auth();
    let res = server
        .post("/api/v1/categories/reassign")
        .add_header(k, v)
        .json(&json!({ "old_category": "OldCat", "new_category": "NewCat" }))
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    let affected = body["affected_ids"].as_array().unwrap();
    assert_eq!(affected.len(), 2);

    // Verify both reassigned
    let (k, v) = auth();
    let tx1: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx1["user_category"], "NewCat");
}

#[tokio::test]
async fn category_unassign() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "ToRemove" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let res = server
        .delete("/api/v1/categories/ToRemove")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    assert!(
        body["affected_ids"]
            .as_array()
            .unwrap()
            .contains(&json!("tx1"))
    );

    // Verify unassigned
    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert!(tx["user_category"].is_null());
}

#[tokio::test]
async fn category_order_save_and_retrieve() {
    let (server, _tmp) = setup();

    let order = vec!["Food", "Transport", "Entertainment"];

    let (k, v) = auth();
    server
        .put("/api/v1/categories/order")
        .add_header(k, v)
        .json(&json!({ "order": order }))
        .await
        .assert_status_ok();

    // Verify via budget view (category_order is returned there)
    let (k, v) = auth();
    let data: serde_json::Value = server
        .get("/api/v1/budget-view/2025-01")
        .add_header(k, v)
        .await
        .json();
    let cat_order: Vec<String> = data["category_order"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(cat_order, vec!["Food", "Transport", "Entertainment"]);
}

#[tokio::test]
async fn category_suggestions_for_transaction() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Assign some categories to build suggestion history
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "Dining" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let res = server
        .get("/api/v1/categories/suggestions/tx2")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
    let suggestions: Vec<String> = res.json();
    // Should return at least one suggestion
    assert!(!suggestions.is_empty());
}

#[tokio::test]
async fn category_suggestions_not_found() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .get("/api/v1/categories/suggestions/nonexistent")
        .add_header(k, v)
        .await;
    res.assert_status(StatusCode::NOT_FOUND);
}

// =======================================================================
// Accounts
// =======================================================================

#[tokio::test]
async fn accounts_list_empty() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server.get("/api/v1/accounts").add_header(k, v).await;
    res.assert_status_ok();
    let accts: serde_json::Value = res.json();
    assert!(accts["accounts"].as_array().unwrap().is_empty());
    assert!(accts["archived"].as_array().unwrap().is_empty());
    assert!(accts["order"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn accounts_appear_after_import() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let accts: serde_json::Value = server.get("/api/v1/accounts").add_header(k, v).await.json();
    let names: Vec<&str> = accts["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"Bank"));
    assert!(names.contains(&"Savings"));
}

#[tokio::test]
async fn account_archive_and_unarchive() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Archive
    let (k, v) = auth();
    server
        .patch("/api/v1/accounts/Bank/archived")
        .add_header(k, v)
        .json(&json!({ "archived": true }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let accts: serde_json::Value = server.get("/api/v1/accounts").add_header(k, v).await.json();
    assert!(
        accts["archived"]
            .as_array()
            .unwrap()
            .contains(&json!("Bank"))
    );

    // Unarchive
    let (k, v) = auth();
    server
        .patch("/api/v1/accounts/Bank/archived")
        .add_header(k, v)
        .json(&json!({ "archived": false }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let accts: serde_json::Value = server.get("/api/v1/accounts").add_header(k, v).await.json();
    assert!(
        !accts["archived"]
            .as_array()
            .unwrap()
            .contains(&json!("Bank"))
    );
}

#[tokio::test]
async fn account_order_save_and_retrieve() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    server
        .put("/api/v1/accounts/order")
        .add_header(k, v)
        .json(&json!({ "order": ["Savings", "Bank"] }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let accts: serde_json::Value = server.get("/api/v1/accounts").add_header(k, v).await.json();
    let order: Vec<&str> = accts["order"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(order, vec!["Savings", "Bank"]);
}

#[tokio::test]
async fn account_archive_nonexistent_is_ok() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/accounts/NoSuch/archived")
        .add_header(k, v)
        .json(&json!({ "archived": true }))
        .await;
    res.assert_status_ok();
}

// =======================================================================
// Settings
// =======================================================================

#[tokio::test]
async fn settings_defaults() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let settings: serde_json::Value = server.get("/api/v1/settings").add_header(k, v).await.json();
    assert!(settings["budget_start_date"].is_null());
    assert!(settings["folded_headers"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn settings_budget_start_date_set_and_clear() {
    let (server, _tmp) = setup();

    // Set
    let (k, v) = auth();
    server
        .put("/api/v1/settings/budget_start_date")
        .add_header(k, v)
        .json(&json!({ "value": "2025-01-01" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let settings: serde_json::Value = server.get("/api/v1/settings").add_header(k, v).await.json();
    assert_eq!(settings["budget_start_date"], "2025-01-01");

    // Clear
    let (k, v) = auth();
    server
        .put("/api/v1/settings/budget_start_date")
        .add_header(k, v)
        .json(&json!({ "value": null }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let settings: serde_json::Value = server.get("/api/v1/settings").add_header(k, v).await.json();
    assert!(settings["budget_start_date"].is_null());
}

#[tokio::test]
async fn settings_budget_start_date_overwrite() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .put("/api/v1/settings/budget_start_date")
        .add_header(k, v)
        .json(&json!({ "value": "2025-01-01" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .put("/api/v1/settings/budget_start_date")
        .add_header(k, v)
        .json(&json!({ "value": "2025-06-01" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let settings: serde_json::Value = server.get("/api/v1/settings").add_header(k, v).await.json();
    assert_eq!(settings["budget_start_date"], "2025-06-01");
}

#[tokio::test]
async fn settings_fold_and_unfold_header() {
    let (server, _tmp) = setup();

    // Fold
    let (k, v) = auth();
    server
        .put("/api/v1/settings/folded_headers")
        .add_header(k, v)
        .json(&json!({ "value": "Essentials" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .put("/api/v1/settings/folded_headers")
        .add_header(k, v)
        .json(&json!({ "value": "Savings" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let settings: serde_json::Value = server.get("/api/v1/settings").add_header(k, v).await.json();
    let folded = settings["folded_headers"].as_array().unwrap();
    assert!(folded.contains(&json!("Essentials")));
    assert!(folded.contains(&json!("Savings")));

    // Unfold one
    let (k, v) = auth();
    server
        .put("/api/v1/settings/unfolded_headers")
        .add_header(k, v)
        .json(&json!({ "value": "Essentials" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let settings: serde_json::Value = server.get("/api/v1/settings").add_header(k, v).await.json();
    let folded = settings["folded_headers"].as_array().unwrap();
    assert!(!folded.contains(&json!("Essentials")));
    assert!(folded.contains(&json!("Savings")));
}

#[tokio::test]
async fn settings_folded_headers_requires_value() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .put("/api/v1/settings/folded_headers")
        .add_header(k, v)
        .json(&json!({ "value": null }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn settings_unfolded_headers_requires_value() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .put("/api/v1/settings/unfolded_headers")
        .add_header(k, v)
        .json(&json!({ "value": null }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn settings_unknown_key_returns_400() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .put("/api/v1/settings/nonexistent_key")
        .add_header(k, v)
        .json(&json!({ "value": "test" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(body["error"].as_str().unwrap().contains("Unknown setting"));
}

// =======================================================================
// Changeset logging
// =======================================================================

#[tokio::test]
async fn changeset_log_records_server_origin() {
    let (server, tmp) = setup();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "500" }))
        .await
        .assert_status_ok();

    let conn = db::open_readonly(tmp.path().to_str().unwrap()).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM changeset_log", [], |r| r.get(0))
        .unwrap();
    assert!(count > 0);

    let device: String = conn
        .query_row(
            "SELECT origin_device FROM changeset_log ORDER BY seq LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(device, "server");
}

#[tokio::test]
async fn changeset_log_increments_sequence() {
    let (server, tmp) = setup();

    // Two separate writes
    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "500" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Transport/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "200" }))
        .await
        .assert_status_ok();

    let conn = db::open_readonly(tmp.path().to_str().unwrap()).unwrap();
    let seqs: Vec<i64> = {
        let mut stmt = conn
            .prepare("SELECT origin_seq FROM changeset_log ORDER BY seq")
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    };
    assert!(seqs.len() >= 2);
    // Sequences should be monotonically increasing
    for w in seqs.windows(2) {
        assert!(w[1] > w[0], "Sequences should increase: {:?}", seqs);
    }
}

#[tokio::test]
async fn changeset_log_has_changeset_blob() {
    let (server, tmp) = setup();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "500" }))
        .await
        .assert_status_ok();

    let conn = db::open_readonly(tmp.path().to_str().unwrap()).unwrap();
    let blob: Vec<u8> = conn
        .query_row(
            "SELECT changeset FROM changeset_log ORDER BY seq LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!blob.is_empty(), "Changeset blob should not be empty");
}

#[tokio::test]
async fn read_operations_dont_create_changesets() {
    let (server, tmp) = setup();

    // Only read operations
    let (k, v) = auth();
    server.get("/api/v1/transactions").add_header(k, v).await;
    let (k, v) = auth();
    server.get("/api/v1/budgets").add_header(k, v).await;
    let (k, v) = auth();
    server.get("/api/v1/settings").add_header(k, v).await;

    let conn = db::open_readonly(tmp.path().to_str().unwrap()).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM changeset_log", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0, "Read operations should not create changesets");
}

// =======================================================================
// 404 on unknown routes
// =======================================================================

#[tokio::test]
async fn unknown_route_returns_404() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server.get("/api/v1/nonexistent").add_header(k, v).await;
    res.assert_status(StatusCode::NOT_FOUND);
}

// =======================================================================
// Cross-cutting: write operations all use correct HTTP methods
// =======================================================================

#[tokio::test]
async fn wrong_http_method_returns_405() {
    let (server, _tmp) = setup();

    // POST to a GET-only endpoint
    let (k, v) = auth();
    let res = server
        .post("/api/v1/transactions")
        .add_header(k, v)
        .json(&json!({}))
        .await;
    res.assert_status(StatusCode::METHOD_NOT_ALLOWED);

    // GET to a POST-only endpoint — "import" matches the {id} path, so it's 405 not 404
    let (k, v) = auth();
    let res = server
        .get("/api/v1/transactions/import")
        .add_header(k, v)
        .await;
    res.assert_status(StatusCode::METHOD_NOT_ALLOWED);
}

// =======================================================================
// End-to-end workflow: full budget lifecycle
// =======================================================================

#[tokio::test]
async fn full_budget_workflow() {
    let (server, _tmp) = setup();

    // 1. Import transactions
    import_fixtures(&server).await;

    // 2. Categorize transactions
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "Dining" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx2/category")
        .add_header(k, v)
        .json(&json!({ "category": "Groceries" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx3/category")
        .add_header(k, v)
        .json(&json!({ "category": "Income" }))
        .await
        .assert_status_ok();

    // 3. Set up budgets
    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Dining/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "200" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Groceries/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "1000" }))
        .await
        .assert_status_ok();

    // 4. Mark income as inflow
    let (k, v) = auth();
    server
        .patch("/api/v1/categories/Income/inflow")
        .add_header(k, v)
        .json(&json!({ "enabled": true }))
        .await
        .assert_status_ok();

    // 5. Set category order
    let (k, v) = auth();
    server
        .put("/api/v1/categories/order")
        .add_header(k, v)
        .json(&json!({ "order": ["Income", "Dining", "Groceries"] }))
        .await
        .assert_status_ok();

    // 6. Create a schedule
    let (k, v) = auth();
    server
        .post("/api/v1/schedules")
        .add_header(k, v)
        .json(&json!({
            "id": "netflix",
            "description": "Netflix",
            "category": "Entertainment",
            "amount": "-129",
            "currency": "DKK",
            "recurrence": { "Monthly": 1 },
            "next_date": "2025-02-01",
            "created_at": "2025-01-01"
        }))
        .await
        .assert_status_ok();

    // 7. Create a target
    let (k, v) = auth();
    server
        .post("/api/v1/targets")
        .add_header(k, v)
        .json(&json!({
            "id": "vacation",
            "category_name": "Vacation",
            "target_amount": "10000",
            "target_date": "2025-12",
            "saved_amount": "0",
            "created_at": "2025-01-01",
            "recurrence": null
        }))
        .await
        .assert_status_ok();

    // 8. Set budget start date
    let (k, v) = auth();
    server
        .put("/api/v1/settings/budget_start_date")
        .add_header(k, v)
        .json(&json!({ "value": "2025-01-01" }))
        .await
        .assert_status_ok();

    // 9. View budget — everything should be reflected
    let (k, v) = auth();
    let data: serde_json::Value = server
        .get("/api/v1/budget-view/2025-01")
        .add_header(k, v)
        .await
        .json();

    assert!(!data["category_sums"].as_array().unwrap().is_empty());
    assert!(!data["transactions"].as_array().unwrap().is_empty());
    assert_eq!(data["budget_start_date"], "2025-01-01");
    assert!(
        data["inflow_categories"]
            .as_array()
            .unwrap()
            .contains(&json!("Income"))
    );
    assert_eq!(
        data["category_order"].as_array().unwrap(),
        &[json!("Income"), json!("Dining"), json!("Groceries")]
    );

    // 10. Approve all transactions
    let (k, v) = auth();
    server
        .post("/api/v1/transactions/bulk/cleared")
        .add_header(k, v)
        .json(&json!({ "ids": ["tx1", "tx2", "tx3"], "cleared": true }))
        .await
        .assert_status_ok();

    // Verify all cleared
    let (k, v) = auth();
    let txns: Vec<serde_json::Value> = server
        .get("/api/v1/transactions")
        .add_header(k, v)
        .await
        .json();
    for tx in &txns {
        assert_eq!(tx["cleared"], true);
    }
}

// =======================================================================
// Concurrent read safety
// =======================================================================

#[tokio::test]
async fn concurrent_reads_dont_conflict() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Fire multiple reads concurrently
    let mut handles = vec![];
    for _ in 0..10 {
        let (k, v) = auth();
        let future = server.get("/api/v1/transactions").add_header(k, v);
        handles.push(future);
    }

    for handle in handles {
        let res = handle.await;
        res.assert_status_ok();
        let txns: Vec<serde_json::Value> = res.json();
        assert_eq!(txns.len(), 3);
    }
}

// =======================================================================
// Special characters in path parameters
// =======================================================================

#[tokio::test]
async fn url_encoded_category_in_budget_path() {
    let (server, _tmp) = setup();

    // Category with spaces — URL-encoded
    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food%20%26%20Drink/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "500" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();
    assert_eq!(budgets["2025-01"]["Food & Drink"], "500");
}

#[tokio::test]
async fn url_encoded_account_name() {
    let (server, _tmp) = setup();

    // Import with special account name
    import_via_api(
        &server,
        &json!([{
            "Id": "tx_special",
            "AccountName": "My Bank (Primary)",
            "Date": "2025-01-01",
            "Amount": -10.0,
            "Balance": 100.0,
            "Currency": "DKK"
        }]),
    )
    .await;

    // Archive using URL-encoded name
    let (k, v) = auth();
    server
        .patch("/api/v1/accounts/My%20Bank%20(Primary)/archived")
        .add_header(k, v)
        .json(&json!({ "archived": true }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let accts: serde_json::Value = server.get("/api/v1/accounts").add_header(k, v).await.json();
    assert!(
        accts["archived"]
            .as_array()
            .unwrap()
            .contains(&json!("My Bank (Primary)"))
    );
}

// =======================================================================
// Negative / zero amounts
// =======================================================================

#[tokio::test]
async fn budget_zero_amount() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "0" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();
    assert_eq!(budgets["2025-01"]["Food"], "0");
}

#[tokio::test]
async fn budget_negative_amount() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "-100" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();
    assert_eq!(budgets["2025-01"]["Food"], "-100");
}

#[tokio::test]
async fn budget_decimal_precision() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "123.45" }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();
    assert_eq!(budgets["2025-01"]["Food"], "123.45");
}

// =======================================================================
// Validation: Month format
// =======================================================================

#[tokio::test]
async fn budget_save_invalid_month_format() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server
        .put("/api/v1/budgets/Food/not-a-month")
        .add_header(k, v)
        .json(&json!({ "amount": "100" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(body["error"].as_str().unwrap().contains("Invalid month"));
}

#[tokio::test]
async fn budget_save_month_13() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server
        .put("/api/v1/budgets/Food/2025-13")
        .add_header(k, v)
        .json(&json!({ "amount": "100" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(body["error"].as_str().unwrap().contains("01–12"));
}

#[tokio::test]
async fn budget_save_month_00() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server
        .put("/api/v1/budgets/Food/2025-00")
        .add_header(k, v)
        .json(&json!({ "amount": "100" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn budget_delete_invalid_month() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server
        .delete("/api/v1/budgets/Food/invalid")
        .add_header(k, v)
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn budget_bulk_invalid_month() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server
        .post("/api/v1/budgets/bulk")
        .add_header(k, v)
        .json(&json!({
            "budgets": [
                { "category": "Food", "month": "bad", "amount": "100" }
            ]
        }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn budget_view_invalid_month() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server
        .get("/api/v1/budget-view/2025-99")
        .add_header(k, v)
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn budget_view_malformed_month() {
    let (server, _tmp) = setup();
    let (k, v) = auth();
    let res = server
        .get("/api/v1/budget-view/not-valid")
        .add_header(k, v)
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

// =======================================================================
// Validation: Empty string inputs
// =======================================================================

#[tokio::test]
async fn update_category_empty_name() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("category cannot be empty")
    );
}

#[tokio::test]
async fn bulk_category_empty_name() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server
        .post("/api/v1/transactions/bulk/category")
        .add_header(k, v)
        .json(&json!({ "ids": ["tx1"], "category": "" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn rename_payee_empty_old() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/transactions/rename-payee")
        .add_header(k, v)
        .json(&json!({ "old_payee": "", "new_payee": "New" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("old_payee cannot be empty")
    );
}

#[tokio::test]
async fn rename_payee_empty_new() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/transactions/rename-payee")
        .add_header(k, v)
        .json(&json!({ "old_payee": "Old", "new_payee": "" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("new_payee cannot be empty")
    );
}

#[tokio::test]
async fn category_rename_empty_old() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/categories/rename")
        .add_header(k, v)
        .json(&json!({ "old_name": "", "new_name": "New" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn category_rename_empty_new() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/categories/rename")
        .add_header(k, v)
        .json(&json!({ "old_name": "Old", "new_name": "" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn category_reassign_empty_old() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/categories/reassign")
        .add_header(k, v)
        .json(&json!({ "old_category": "", "new_category": "New" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn category_reassign_empty_new() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/categories/reassign")
        .add_header(k, v)
        .json(&json!({ "old_category": "Old", "new_category": "" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn schedule_rename_payee_empty_old() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/schedules/rename-payee")
        .add_header(k, v)
        .json(&json!({ "old_payee": "", "new_payee": "New" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn schedule_rename_payee_empty_new() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/schedules/rename-payee")
        .add_header(k, v)
        .json(&json!({ "old_payee": "Old", "new_payee": "" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

// =======================================================================
// Validation: Path param / body ID mismatch
// =======================================================================

#[tokio::test]
async fn schedule_update_id_mismatch() {
    let (server, _tmp) = setup();

    // Create a schedule first
    let (k, v) = auth();
    server
        .post("/api/v1/schedules")
        .add_header(k, v)
        .json(&make_schedule("s1", "Netflix", "-129"))
        .await
        .assert_status_ok();

    // Try to PUT with mismatched IDs
    let (k, v) = auth();
    let res = server
        .put("/api/v1/schedules/s1")
        .add_header(k, v)
        .json(&make_schedule("s999", "Netflix", "-129"))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(body["error"].as_str().unwrap().contains("does not match"));
}

#[tokio::test]
async fn target_update_id_mismatch() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .post("/api/v1/targets")
        .add_header(k, v)
        .json(&make_target("t1", "Vacation", "10000"))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let res = server
        .put("/api/v1/targets/t1")
        .add_header(k, v)
        .json(&make_target("t999", "Vacation", "10000"))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(body["error"].as_str().unwrap().contains("does not match"));
}

// =======================================================================
// Error paths: Non-existent resources on write endpoints
// =======================================================================

#[tokio::test]
async fn update_cleared_nonexistent_tx() {
    let (server, _tmp) = setup();

    // Updating cleared on a non-existent transaction should succeed silently
    // (SQLite UPDATE on non-matching row is not an error)
    let (k, v) = auth();
    let res = server
        .patch("/api/v1/transactions/nonexistent/cleared")
        .add_header(k, v)
        .json(&json!({ "cleared": true }))
        .await;
    res.assert_status_ok();
}

#[tokio::test]
async fn update_next_month_nonexistent_tx() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/transactions/nonexistent/next-month")
        .add_header(k, v)
        .json(&json!({ "next_month": true }))
        .await;
    res.assert_status_ok();
}

#[tokio::test]
async fn update_category_nonexistent_tx() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/transactions/nonexistent/category")
        .add_header(k, v)
        .json(&json!({ "category": "Food" }))
        .await;
    res.assert_status_ok();
}

#[tokio::test]
async fn delete_nonexistent_schedule() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .delete("/api/v1/schedules/nonexistent")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
}

#[tokio::test]
async fn delete_nonexistent_target() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .delete("/api/v1/targets/nonexistent")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
}

#[tokio::test]
async fn delete_nonexistent_budget() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .delete("/api/v1/budgets/NoCategory/2025-01")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
}

// =======================================================================
// Error paths: Malformed JSON bodies
// =======================================================================

#[tokio::test]
async fn update_category_wrong_field_type() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": 123 }))
        .await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn update_cleared_wrong_field_type() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/transactions/tx1/cleared")
        .add_header(k, v)
        .json(&json!({ "cleared": "not-a-bool" }))
        .await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn update_next_month_wrong_field_type() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/transactions/tx1/next-month")
        .add_header(k, v)
        .json(&json!({ "next_month": "not-a-bool" }))
        .await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn update_category_missing_field() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "wrong_field": "Food" }))
        .await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn bulk_category_missing_ids_field() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/transactions/bulk/category")
        .add_header(k, v)
        .json(&json!({ "category": "Food" }))
        .await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn schedule_create_missing_fields() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/schedules")
        .add_header(k, v)
        .json(&json!({ "id": "s1" }))
        .await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn target_create_missing_fields() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/targets")
        .add_header(k, v)
        .json(&json!({ "id": "t1" }))
        .await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn budget_save_invalid_amount() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "not-a-number" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(body["error"].as_str().unwrap().contains("Invalid amount"));
}

#[tokio::test]
async fn toggle_hidden_missing_enabled() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/categories/Food/hidden")
        .add_header(k, v)
        .json(&json!({ "wrong_field": true }))
        .await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn toggle_archived_missing_field() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .patch("/api/v1/accounts/Bank/archived")
        .add_header(k, v)
        .json(&json!({ "wrong_field": true }))
        .await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
}

// =======================================================================
// Data verification: Bulk and delete operations
// =======================================================================

#[tokio::test]
async fn bulk_cleared_verifies_all_updated() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    server
        .post("/api/v1/transactions/bulk/cleared")
        .add_header(k, v)
        .json(&json!({ "ids": ["tx1", "tx2"], "cleared": true }))
        .await
        .assert_status_ok();

    // Verify each transaction individually
    let (k, v) = auth();
    let tx1: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx1["cleared"], true);

    let (k, v) = auth();
    let tx2: serde_json::Value = server
        .get("/api/v1/transactions/tx2")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx2["cleared"], true);

    // tx3 should remain uncleared
    let (k, v) = auth();
    let tx3: serde_json::Value = server
        .get("/api/v1/transactions/tx3")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx3["cleared"], false);
}

#[tokio::test]
async fn bulk_next_month_verifies_all_updated() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    server
        .post("/api/v1/transactions/bulk/next-month")
        .add_header(k, v)
        .json(&json!({ "ids": ["tx1", "tx3"], "next_month": true }))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let tx1: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx1["next_month"], true);

    let (k, v) = auth();
    let tx2: serde_json::Value = server
        .get("/api/v1/transactions/tx2")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx2["next_month"], false);

    let (k, v) = auth();
    let tx3: serde_json::Value = server
        .get("/api/v1/transactions/tx3")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx3["next_month"], true);
}

#[tokio::test]
async fn budget_delete_verifies_removal() {
    let (server, _tmp) = setup();

    // Create budget
    let (k, v) = auth();
    server
        .put("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .json(&json!({ "amount": "500" }))
        .await
        .assert_status_ok();

    // Verify it exists
    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();
    assert_eq!(budgets["2025-01"]["Food"], "500");

    // Delete it
    let (k, v) = auth();
    server
        .delete("/api/v1/budgets/Food/2025-01")
        .add_header(k, v)
        .await
        .assert_status_ok();

    // Verify it's gone
    let (k, v) = auth();
    let budgets: serde_json::Value = server.get("/api/v1/budgets").add_header(k, v).await.json();
    assert!(budgets.as_object().unwrap().is_empty() || budgets["2025-01"].is_null());
}

#[tokio::test]
async fn rename_payee_verifies_all_affected() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Rename "Coffee Shop" to "Coffee Place"
    let (k, v) = auth();
    let res: serde_json::Value = server
        .post("/api/v1/transactions/rename-payee")
        .add_header(k, v)
        .json(&json!({ "old_payee": "Coffee Shop", "new_payee": "Coffee Place" }))
        .await
        .json();
    let affected = res["affected_ids"].as_array().unwrap();
    assert_eq!(affected.len(), 1);

    // Verify the renamed transaction
    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx["description"], "Coffee Place");
}

#[tokio::test]
async fn category_rename_verifies_all_affected() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Categorize tx1 first
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "Dining" }))
        .await
        .assert_status_ok();

    // Rename category
    let (k, v) = auth();
    let res: serde_json::Value = server
        .post("/api/v1/categories/rename")
        .add_header(k, v)
        .json(&json!({ "old_name": "Dining", "new_name": "Restaurants" }))
        .await
        .json();
    assert!(res["ok"].as_bool().unwrap());

    // Verify the transaction has the new category
    let (k, v) = auth();
    let tx: serde_json::Value = server
        .get("/api/v1/transactions/tx1")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(tx["user_category"], "Restaurants");
}

#[tokio::test]
async fn target_delete_verifies_removal() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .post("/api/v1/targets")
        .add_header(k, v)
        .json(&make_target("t1", "Vacation", "10000"))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let targets: Vec<serde_json::Value> =
        server.get("/api/v1/targets").add_header(k, v).await.json();
    assert_eq!(targets.len(), 1);

    let (k, v) = auth();
    server
        .delete("/api/v1/targets/t1")
        .add_header(k, v)
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let targets: Vec<serde_json::Value> =
        server.get("/api/v1/targets").add_header(k, v).await.json();
    assert!(targets.is_empty());
}

#[tokio::test]
async fn schedule_delete_verifies_removal() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    server
        .post("/api/v1/schedules")
        .add_header(k, v)
        .json(&make_schedule("s1", "Netflix", "-129"))
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let schedules: Vec<serde_json::Value> = server
        .get("/api/v1/schedules")
        .add_header(k, v)
        .await
        .json();
    assert_eq!(schedules.len(), 1);

    let (k, v) = auth();
    server
        .delete("/api/v1/schedules/s1")
        .add_header(k, v)
        .await
        .assert_status_ok();

    let (k, v) = auth();
    let schedules: Vec<serde_json::Value> = server
        .get("/api/v1/schedules")
        .add_header(k, v)
        .await
        .json();
    assert!(schedules.is_empty());
}

// =======================================================================
// Error response format consistency
// =======================================================================

#[tokio::test]
async fn error_responses_have_error_field() {
    let (server, _tmp) = setup();

    // 401 - no auth
    let res = server.get("/api/v1/transactions").await;
    res.assert_status(StatusCode::UNAUTHORIZED);

    // 400 - bad request
    let (k, v) = auth();
    let res = server
        .put("/api/v1/budgets/Food/bad-month")
        .add_header(k, v)
        .json(&json!({ "amount": "100" }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json();
    assert!(
        body.get("error").is_some(),
        "400 response should have 'error' field"
    );

    // 404 - not found
    let (k, v) = auth();
    let res = server
        .get("/api/v1/transactions/does-not-exist")
        .add_header(k, v)
        .await;
    res.assert_status(StatusCode::NOT_FOUND);
    let body: serde_json::Value = res.json();
    assert!(
        body.get("error").is_some(),
        "404 response should have 'error' field"
    );
}

// =======================================================================
// Sync: Push / Pull / Baseline
// =======================================================================

/// Creates a changeset by importing transactions into a temporary database
/// and capturing the session diff.
fn make_import_changeset(transactions_json: &str) -> Vec<u8> {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    db::init_db(&conn).unwrap();
    let (_, changeset) =
        db::capture_changeset(&conn, |c| db::import_transactions(c, transactions_json)).unwrap();
    changeset.expect("import should produce a changeset")
}

#[tokio::test]
async fn sync_push_stores_changeset() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let changeset = make_import_changeset(
        r#"[{"Id":"push1","AccountName":"Bank","Date":"2025-02-01","Description":"Push test","CategoryName":"Test","Amount":-10.0,"Balance":990.0,"Currency":"DKK"}]"#,
    );
    let b64 = STANDARD.encode(&changeset);

    let (k, v) = auth();
    let res = server
        .post("/api/v1/sync/push")
        .add_header(k, v)
        .json(&json!({
            "device_id": "device-a",
            "seq": 1,
            "changeset": b64,
        }))
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    assert!(body["server_seq"].as_i64().unwrap() >= 1);
}

#[tokio::test]
async fn sync_push_duplicate_returns_409() {
    let (server, _tmp) = setup();

    let changeset = make_import_changeset(
        r#"[{"Id":"dup1","AccountName":"Bank","Date":"2025-02-01","Description":"Dup","CategoryName":"Test","Amount":-5.0,"Balance":995.0,"Currency":"DKK"}]"#,
    );
    let b64 = STANDARD.encode(&changeset);

    let payload = json!({
        "device_id": "device-b",
        "seq": 1,
        "changeset": b64,
    });

    let (k, v) = auth();
    let res = server
        .post("/api/v1/sync/push")
        .add_header(k.clone(), v.clone())
        .json(&payload)
        .await;
    res.assert_status_ok();

    // Second push with same (device_id, seq) should be 409
    let res2 = server
        .post("/api/v1/sync/push")
        .add_header(k, v)
        .json(&payload)
        .await;
    res2.assert_status(StatusCode::CONFLICT);
}

#[tokio::test]
async fn sync_pull_returns_changesets_from_other_devices() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Push a changeset from device-a
    let changeset = make_import_changeset(
        r#"[{"Id":"pull1","AccountName":"Bank","Date":"2025-03-01","Description":"Pull test","CategoryName":"Test","Amount":-20.0,"Balance":980.0,"Currency":"DKK"}]"#,
    );
    let b64 = STANDARD.encode(&changeset);

    let (k, v) = auth();
    server
        .post("/api/v1/sync/push")
        .add_header(k.clone(), v.clone())
        .json(&json!({
            "device_id": "device-a",
            "seq": 1,
            "changeset": b64,
        }))
        .await
        .assert_status_ok();

    // Pull from device-b should see device-a's changeset (plus server changesets from import)
    let res = server
        .get("/api/v1/sync/pull?since=0&device_id=device-b")
        .add_header(k.clone(), v.clone())
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    let changesets = body["changesets"].as_array().unwrap();
    assert!(
        !changesets.is_empty(),
        "device-b should see device-a's changeset"
    );
    let has_device_a = changesets.iter().any(|c| c["origin_device"] == "device-a");
    assert!(has_device_a, "should contain device-a changeset");
    assert!(body["latest_seq"].as_i64().unwrap() >= 1);

    // Pull from device-a should NOT see its own changeset
    let res2 = server
        .get("/api/v1/sync/pull?since=0&device_id=device-a")
        .add_header(k, v)
        .await;
    res2.assert_status_ok();
    let body2: serde_json::Value = res2.json();
    let own_changesets: Vec<_> = body2["changesets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["origin_device"] == "device-a")
        .collect();
    assert!(
        own_changesets.is_empty(),
        "device-a should not see its own changesets"
    );
}

#[tokio::test]
async fn sync_pull_since_filters_old_changesets() {
    let (server, _tmp) = setup();

    // Push two changesets
    for i in 1..=2 {
        let changeset = make_import_changeset(&format!(
            r#"[{{"Id":"since{}","AccountName":"Bank","Date":"2025-04-01","Description":"Since test {}","CategoryName":"Test","Amount":-{}.0,"Balance":900.0,"Currency":"DKK"}}]"#,
            i, i, i
        ));
        let b64 = STANDARD.encode(&changeset);
        let (k, v) = auth();
        server
            .post("/api/v1/sync/push")
            .add_header(k, v)
            .json(&json!({
                "device_id": "device-c",
                "seq": i,
                "changeset": b64,
            }))
            .await
            .assert_status_ok();
    }

    // Pull with since=first_seq should only return the second changeset
    let (k, v) = auth();
    let all = server
        .get("/api/v1/sync/pull?since=0&device_id=device-d")
        .add_header(k.clone(), v.clone())
        .await;
    let all_body: serde_json::Value = all.json();
    let all_changesets = all_body["changesets"].as_array().unwrap();
    assert!(all_changesets.len() >= 2);

    let first_seq = all_changesets[0]["seq"].as_i64().unwrap();
    let filtered = server
        .get(&format!(
            "/api/v1/sync/pull?since={}&device_id=device-d",
            first_seq
        ))
        .add_header(k, v)
        .await;
    let filtered_body: serde_json::Value = filtered.json();
    let filtered_changesets = filtered_body["changesets"].as_array().unwrap();
    assert!(
        filtered_changesets.len() < all_changesets.len(),
        "since filter should exclude earlier changesets"
    );
}

#[tokio::test]
async fn sync_push_then_pull_roundtrip() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    // Push a category update changeset from device-a
    let changeset = make_import_changeset(
        r#"[{"Id":"rt1","AccountName":"Bank","Date":"2025-05-01","Description":"Roundtrip","CategoryName":"Test","Amount":-50.0,"Balance":950.0,"Currency":"DKK"}]"#,
    );
    let b64 = STANDARD.encode(&changeset);

    let (k, v) = auth();
    let push_res = server
        .post("/api/v1/sync/push")
        .add_header(k.clone(), v.clone())
        .json(&json!({
            "device_id": "device-x",
            "seq": 1,
            "changeset": b64,
        }))
        .await;
    push_res.assert_status_ok();

    // Pull from device-y and apply to a separate database
    let pull_res = server
        .get("/api/v1/sync/pull?since=0&device_id=device-y")
        .add_header(k, v)
        .await;
    pull_res.assert_status_ok();
    let pull_body: serde_json::Value = pull_res.json();
    let pulled = pull_body["changesets"].as_array().unwrap();
    assert!(!pulled.is_empty());

    // Verify we can decode and apply the changeset
    let cs_b64 = pulled.last().unwrap()["changeset"].as_str().unwrap();
    let cs_bytes = STANDARD.decode(cs_b64).unwrap();

    let target_conn = rusqlite::Connection::open_in_memory().unwrap();
    db::init_db(&target_conn).unwrap();
    shellout_core::sync::apply_changeset(&target_conn, &cs_bytes).unwrap();

    // Verify the transaction landed in the target database
    let count: i64 = target_conn
        .query_row(
            "SELECT COUNT(*) FROM transactions WHERE id = 'rt1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1, "roundtrip transaction should exist in target db");
}

#[tokio::test]
async fn sync_baseline_returns_database() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server.get("/api/v1/sync/baseline").add_header(k, v).await;
    res.assert_status_ok();

    // Check content-type header
    let content_type = res.headers().get("content-type").unwrap().to_str().unwrap();
    assert_eq!(content_type, "application/octet-stream");

    // Check X-Latest-Seq header exists
    let latest_seq = res.headers().get("x-latest-seq").unwrap().to_str().unwrap();
    let seq: i64 = latest_seq.parse().unwrap();
    assert!(seq >= 0);

    // Verify the response body is a valid SQLite database
    let body = res.as_bytes();
    assert!(
        body.len() > 100,
        "baseline should be a non-trivial database"
    );
    assert_eq!(
        &body[..16],
        b"SQLite format 3\0",
        "should start with SQLite header"
    );

    // Write to temp file and verify we can open it
    let tmp = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(tmp.path(), body).unwrap();
    let conn = rusqlite::Connection::open(tmp.path()).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM transactions", [], |row| row.get(0))
        .unwrap();
    assert_eq!(
        count, 3,
        "baseline should contain all 3 fixture transactions"
    );
}

#[tokio::test]
async fn sync_push_invalid_base64_returns_400() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .post("/api/v1/sync/push")
        .add_header(k, v)
        .json(&json!({
            "device_id": "device-bad",
            "seq": 1,
            "changeset": "not-valid-base64!!!",
        }))
        .await;
    res.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn sync_pull_empty_when_no_changesets() {
    let (server, _tmp) = setup();

    let (k, v) = auth();
    let res = server
        .get("/api/v1/sync/pull?since=0&device_id=new-device")
        .add_header(k, v)
        .await;
    res.assert_status_ok();
    let body: serde_json::Value = res.json();
    assert!(body["changesets"].as_array().unwrap().is_empty());
    assert_eq!(body["latest_seq"], 0);
}

#[tokio::test]
async fn sync_endpoints_require_auth() {
    let (server, _tmp) = setup();

    let push_res = server
        .post("/api/v1/sync/push")
        .json(&json!({
            "device_id": "x",
            "seq": 1,
            "changeset": "AA==",
        }))
        .await;
    push_res.assert_status(StatusCode::UNAUTHORIZED);

    let pull_res = server.get("/api/v1/sync/pull?since=0&device_id=x").await;
    pull_res.assert_status(StatusCode::UNAUTHORIZED);

    let baseline_res = server.get("/api/v1/sync/baseline").await;
    baseline_res.assert_status(StatusCode::UNAUTHORIZED);
}

// =======================================================================
// Sync: Duplicate push does not mutate DB (atomicity regression)
// =======================================================================

#[tokio::test]
async fn sync_push_duplicate_does_not_apply_second_changeset() {
    let (server, tmp) = setup();
    import_fixtures(&server).await;

    // Push A: import tx "atom1"
    let changeset_a = make_import_changeset(
        r#"[{"Id":"atom1","AccountName":"Bank","Date":"2025-04-01","Description":"First push","CategoryName":"Test","Amount":-10.0,"Balance":990.0,"Currency":"DKK"}]"#,
    );
    let b64_a = STANDARD.encode(&changeset_a);
    let (k, v) = auth();
    let res = server
        .post("/api/v1/sync/push")
        .add_header(k.clone(), v.clone())
        .json(&json!({
            "device_id": "d1",
            "seq": 1,
            "changeset": b64_a,
        }))
        .await;
    res.assert_status_ok();

    // Push B: different changeset but same (d1, 1) — should be rejected
    let changeset_b = make_import_changeset(
        r#"[{"Id":"atom2","AccountName":"Bank","Date":"2025-04-02","Description":"Second push","CategoryName":"Test","Amount":-20.0,"Balance":970.0,"Currency":"DKK"}]"#,
    );
    let b64_b = STANDARD.encode(&changeset_b);
    let res2 = server
        .post("/api/v1/sync/push")
        .add_header(k.clone(), v.clone())
        .json(&json!({
            "device_id": "d1",
            "seq": 1,
            "changeset": b64_b,
        }))
        .await;
    res2.assert_status(StatusCode::CONFLICT);

    // Verify: atom1 exists, atom2 does NOT
    let db_path = tmp.path().to_str().unwrap();
    let conn = db::open_readonly(db_path).unwrap();
    let atom1_exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM transactions WHERE id = 'atom1')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(atom1_exists, "First push should have persisted");

    let atom2_exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM transactions WHERE id = 'atom2')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(
        !atom2_exists,
        "Second push (duplicate) should NOT have persisted"
    );

    // Verify only one log row for (d1, 1)
    let log_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM changeset_log WHERE origin_device = 'd1' AND origin_seq = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        log_count, 1,
        "Only one changeset_log row should exist for (d1, 1)"
    );
}

// =======================================================================
// Sync: Server-origin write atomicity (with_write rollback on log failure)
// =======================================================================

#[tokio::test]
async fn server_write_rolls_back_on_changeset_log_conflict() {
    let tmp = tempfile::NamedTempFile::new().unwrap();
    let db_path = tmp.path().to_str().unwrap();
    let api_key = "test-key";

    let state = shellout_server::state::AppState::new(db_path, api_key).unwrap();

    // Pre-seed a conflicting changeset_log row for (server, 1).
    // AppState starts seq at 1 (since MAX(seq) from changeset_log is 0).
    {
        let conn = state.write_conn.lock().unwrap();
        conn.execute(
            "INSERT INTO changeset_log (origin_device, origin_seq, changeset) VALUES ('server', 1, X'00')",
            [],
        )
        .unwrap();
    }

    // Now do a write that produces a changeset — the changeset_log insert
    // should fail (origin_device='server', origin_seq=1 already exists),
    // and the business write should be rolled back.
    let result = state.with_write(|conn| {
        db::import_transactions(
            conn,
            r#"[{"Id":"rollback1","AccountName":"Bank","Date":"2025-05-01","Description":"Should rollback","CategoryName":"Test","Amount":-5.0,"Balance":995.0,"Currency":"DKK"}]"#,
        )
    });

    assert!(
        result.is_err(),
        "with_write should fail when changeset_log insert conflicts"
    );

    // Verify the business write was rolled back
    let conn = db::open_readonly(db_path).unwrap();
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM transactions WHERE id = 'rollback1')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!exists, "Transaction should NOT exist after rollback");
}

// =======================================================================
// Transactions — Conditional GET (ETag / 304)
// =======================================================================

fn if_none_match(etag: &str) -> (HeaderName, HeaderValue) {
    (
        HeaderName::from_static("if-none-match"),
        HeaderValue::from_str(etag).unwrap(),
    )
}

fn etag_of(res: &axum_test::TestResponse) -> String {
    res.headers()
        .get("etag")
        .expect("response should carry an ETag")
        .to_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn list_transactions_returns_etag() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server.get("/api/v1/transactions").add_header(k, v).await;
    res.assert_status_ok();
    assert!(res.headers().get("etag").is_some());
}

#[tokio::test]
async fn list_transactions_304_when_unchanged() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server.get("/api/v1/transactions").add_header(k, v).await;
    let etag = etag_of(&res);

    // Re-fetch with the same ETag → 304 with no body.
    let (k, v) = auth();
    let (ik, iv) = if_none_match(&etag);
    let res = server
        .get("/api/v1/transactions")
        .add_header(k, v)
        .add_header(ik, iv)
        .await;
    res.assert_status(StatusCode::NOT_MODIFIED);
    assert!(res.as_bytes().is_empty(), "304 must have an empty body");
    assert_eq!(etag_of(&res), etag, "304 should echo the matched ETag");
}

#[tokio::test]
async fn list_transactions_200_with_new_etag_after_write() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let res = server.get("/api/v1/transactions").add_header(k, v).await;
    let stale_etag = etag_of(&res);

    // Any synced write bumps the global changeset sequence, invalidating the ETag.
    let (k, v) = auth();
    server
        .patch("/api/v1/transactions/tx1/category")
        .add_header(k, v)
        .json(&json!({ "category": "Dining" }))
        .await
        .assert_status_ok();

    // The stale ETag no longer matches → full 200 with a fresh ETag.
    let (k, v) = auth();
    let (ik, iv) = if_none_match(&stale_etag);
    let res = server
        .get("/api/v1/transactions")
        .add_header(k, v)
        .add_header(ik, iv)
        .await;
    res.assert_status_ok();
    assert_ne!(
        etag_of(&res),
        stale_etag,
        "ETag should change after a write"
    );
    let txns: Vec<serde_json::Value> = res.json();
    assert_eq!(txns.len(), 3);
}

#[tokio::test]
async fn list_transactions_etag_stable_across_reads() {
    let (server, _tmp) = setup();
    import_fixtures(&server).await;

    let (k, v) = auth();
    let first = etag_of(&server.get("/api/v1/transactions").add_header(k, v).await);
    let (k, v) = auth();
    let second = etag_of(&server.get("/api/v1/transactions").add_header(k, v).await);
    assert_eq!(first, second, "repeated reads must yield the same ETag");
}
