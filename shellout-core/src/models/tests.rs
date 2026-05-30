//! Characterization tests for `JsonTransaction` deserialization and
//! `JsonTransaction::into_transaction()` — including the deterministic-hash
//! fallback used for transactions with no `Id` field.
//!
//! These tests pin behaviour that the dedup path (`shellout-core::db::
//! import_transactions`) depends on. The hash is the layer below
//! `INSERT OR IGNORE`: when a JSON record has no `Id`, the synthesised
//! `gen_<hex>` ID is what dedup keys on. If the hash output changes
//! across Rust toolchain bumps, previously-skipped records would
//! suddenly re-import as duplicates. These tests are the canary.

use super::*;

// ---------------------------------------------------------------------------
// JsonTransaction → Transaction conversion: explicit ID path
// ---------------------------------------------------------------------------

#[test]
fn into_transaction_preserves_explicit_id() {
    let jt = JsonTransaction {
        id: Some("supplied-id-123".into()),
        account_name: Some("Bank".into()),
        date: "2025-01-15".into(),
        description: Some("Coffee".into()),
        category_name: Some("Food".into()),
        amount: dec!(-45.50),
        balance: dec!(1000),
        currency: Some("DKK".into()),
    };
    assert_eq!(jt.into_transaction().id, "supplied-id-123");
}

#[test]
fn into_transaction_preserves_all_fields_when_provided() {
    let jt = JsonTransaction {
        id: Some("tx1".into()),
        account_name: Some("Checking".into()),
        date: "2025-06-15".into(),
        description: Some("Grocery Store".into()),
        category_name: Some("Groceries".into()),
        amount: dec!(-123.45),
        balance: dec!(876.55),
        currency: Some("USD".into()),
    };
    let t = jt.into_transaction();
    assert_eq!(t.id, "tx1");
    assert_eq!(t.account_name, "Checking");
    assert_eq!(t.date, "2025-06-15");
    assert_eq!(t.description, "Grocery Store");
    assert_eq!(t.category_name, "Groceries");
    assert_eq!(t.amount, dec!(-123.45));
    assert_eq!(t.balance, dec!(876.55));
    assert_eq!(t.currency, "USD");
    assert!(t.user_category.is_none());
    assert!(!t.cleared);
    assert!(!t.next_month);
    assert!(t.notes.is_none());
}

// ---------------------------------------------------------------------------
// JsonTransaction → Transaction conversion: default-field behaviour
// ---------------------------------------------------------------------------

/// Builds a minimal `JsonTransaction` with only required fields (`date`,
/// `amount`, `balance`). Mirrors what the API tests in
/// `shellout-server/tests/api_tests.rs::import_with_optional_fields_missing`
/// exercise at the HTTP layer.
fn minimal_jt() -> JsonTransaction {
    JsonTransaction {
        id: None,
        account_name: None,
        date: "2025-03-01".into(),
        description: None,
        category_name: None,
        amount: dec!(-50),
        balance: dec!(200),
        currency: None,
    }
}

#[test]
fn into_transaction_defaults_missing_account_name_to_empty_string() {
    assert_eq!(minimal_jt().into_transaction().account_name, "");
}

#[test]
fn into_transaction_defaults_missing_description_to_empty_string() {
    assert_eq!(minimal_jt().into_transaction().description, "");
}

#[test]
fn into_transaction_defaults_missing_category_name_to_empty_string() {
    assert_eq!(minimal_jt().into_transaction().category_name, "");
}

#[test]
fn into_transaction_defaults_missing_currency_to_dkk() {
    assert_eq!(minimal_jt().into_transaction().currency, "DKK");
}

#[test]
fn into_transaction_user_category_is_none_after_conversion() {
    assert!(minimal_jt().into_transaction().user_category.is_none());
}

#[test]
fn into_transaction_cleared_is_false_after_conversion() {
    assert!(!minimal_jt().into_transaction().cleared);
}

#[test]
fn into_transaction_next_month_is_false_after_conversion() {
    assert!(!minimal_jt().into_transaction().next_month);
}

#[test]
fn into_transaction_notes_is_none_after_conversion() {
    assert!(minimal_jt().into_transaction().notes.is_none());
}

// ---------------------------------------------------------------------------
// Deterministic-hash fallback for missing IDs
// ---------------------------------------------------------------------------

#[test]
fn into_transaction_synthesises_id_when_missing_with_gen_prefix() {
    let id = minimal_jt().into_transaction().id;
    assert!(
        id.starts_with("gen_"),
        "synthesised ID should start with 'gen_', got: {id}"
    );
    assert_eq!(
        id.len(),
        4 + 16,
        "synthesised ID should be 'gen_' + 16 hex chars, got: {id}"
    );
    assert!(
        id.chars().skip(4).all(|c| c.is_ascii_hexdigit()),
        "synthesised ID payload should be lowercase hex, got: {id}"
    );
}

#[test]
fn into_transaction_synthesised_id_is_deterministic_for_same_inputs() {
    // Two records with identical inputs must produce identical IDs.
    // This is what the dedup path depends on: a second import of the
    // same Spiir dump must skip records, not duplicate them.
    let a = minimal_jt().into_transaction().id;
    let b = minimal_jt().into_transaction().id;
    assert_eq!(a, b);
}

#[test]
fn into_transaction_synthesised_id_changes_with_date() {
    let base = minimal_jt().into_transaction().id;
    let mut other = minimal_jt();
    other.date = "2025-03-02".into();
    let varied = other.into_transaction().id;
    assert_ne!(base, varied);
}

#[test]
fn into_transaction_synthesised_id_changes_with_amount() {
    let base = minimal_jt().into_transaction().id;
    let mut other = minimal_jt();
    other.amount = dec!(-51);
    let varied = other.into_transaction().id;
    assert_ne!(base, varied);
}

#[test]
fn into_transaction_synthesised_id_changes_with_description() {
    let base = minimal_jt().into_transaction().id;
    let mut other = minimal_jt();
    other.description = Some("Coffee".into());
    let varied = other.into_transaction().id;
    assert_ne!(base, varied);
}

#[test]
fn into_transaction_synthesised_id_changes_with_account_name() {
    let base = minimal_jt().into_transaction().id;
    let mut other = minimal_jt();
    other.account_name = Some("Bank".into());
    let varied = other.into_transaction().id;
    assert_ne!(base, varied);
}

#[test]
fn into_transaction_synthesised_id_unaffected_by_balance() {
    // Balance is NOT hashed — only date, amount, description, account_name.
    // Two records with different balances but otherwise identical content
    // should collide (and `INSERT OR IGNORE` will drop one). This is a
    // surprising-but-current behaviour worth pinning explicitly.
    let base = minimal_jt().into_transaction().id;
    let mut other = minimal_jt();
    other.balance = dec!(999_999);
    let varied = other.into_transaction().id;
    assert_eq!(base, varied);
}

#[test]
fn into_transaction_synthesised_id_unaffected_by_currency() {
    // Currency is NOT hashed either. Same content in two currencies
    // collides under dedup.
    let base = minimal_jt().into_transaction().id;
    let mut other = minimal_jt();
    other.currency = Some("USD".into());
    let varied = other.into_transaction().id;
    assert_eq!(base, varied);
}

#[test]
fn into_transaction_synthesised_id_unaffected_by_category_name() {
    // Category is NOT hashed. Same content in two categories collides.
    let base = minimal_jt().into_transaction().id;
    let mut other = minimal_jt();
    other.category_name = Some("Food".into());
    let varied = other.into_transaction().id;
    assert_eq!(base, varied);
}

#[test]
fn into_transaction_synthesised_id_treats_missing_and_empty_description_alike() {
    // The hash uses `description.as_deref().unwrap_or("")` so a missing
    // description and an empty-string description hash identically.
    let a = minimal_jt();
    let mut b = minimal_jt();
    b.description = Some(String::new());
    assert_eq!(a.into_transaction().id, b.into_transaction().id);
}

#[test]
fn into_transaction_synthesised_id_treats_missing_and_empty_account_name_alike() {
    let a = minimal_jt();
    let mut b = minimal_jt();
    b.account_name = Some(String::new());
    assert_eq!(a.into_transaction().id, b.into_transaction().id);
}

// ---------------------------------------------------------------------------
// JsonTransaction serde deserialization
// ---------------------------------------------------------------------------

#[test]
fn json_transaction_deserializes_pascalcase_field_names() {
    let json = r#"{
        "Id": "tx1",
        "AccountName": "Checking",
        "Date": "2025-01-15",
        "Description": "Coffee Shop",
        "CategoryName": "Food",
        "Amount": -45.0,
        "Balance": 1000.0,
        "Currency": "DKK"
    }"#;
    let jt: JsonTransaction = serde_json::from_str(json).unwrap();
    assert_eq!(jt.id.as_deref(), Some("tx1"));
    assert_eq!(jt.account_name.as_deref(), Some("Checking"));
    assert_eq!(jt.date, "2025-01-15");
    assert_eq!(jt.description.as_deref(), Some("Coffee Shop"));
    assert_eq!(jt.category_name.as_deref(), Some("Food"));
    assert_eq!(jt.amount, dec!(-45));
    assert_eq!(jt.balance, dec!(1000));
    assert_eq!(jt.currency.as_deref(), Some("DKK"));
}

#[test]
fn json_transaction_treats_null_amount_and_balance_as_zero() {
    // `deserialize_nullable_decimal` (the custom deserializer applied to
    // `amount` and `balance`) converts JSON `null` into `Decimal::ZERO`.
    // Note: the fields must still be PRESENT in the JSON — `deserialize_with`
    // is invoked per-field, so a wholly-missing key is a serde error, not
    // a default value. See `json_transaction_requires_date_amount_balance`.
    let json = r#"{
        "Date": "2025-01-01",
        "Amount": null,
        "Balance": null
    }"#;
    let jt: JsonTransaction = serde_json::from_str(json).unwrap();
    assert_eq!(jt.amount, Decimal::ZERO);
    assert_eq!(jt.balance, Decimal::ZERO);
}

#[test]
fn json_transaction_requires_date_amount_balance() {
    // `date` is the only fully-required field. `amount` and `balance` look
    // optional because of `deserialize_nullable_decimal`, but that
    // deserializer only handles JSON null — a missing key is still
    // rejected because there's no `#[serde(default)]` on the field. So
    // the de-facto minimum keyset is { Date, Amount, Balance }. Anything
    // less fails. Pin this here so future "make Amount truly optional"
    // refactors are caught by an updated test rather than silent data loss.
    let with_all_three: JsonTransaction =
        serde_json::from_str(r#"{"Date":"2025-01-01","Amount":0,"Balance":0}"#).unwrap();
    assert_eq!(with_all_three.date, "2025-01-01");

    assert!(serde_json::from_str::<JsonTransaction>(r#"{"Amount":0,"Balance":0}"#).is_err());
    assert!(
        serde_json::from_str::<JsonTransaction>(r#"{"Date":"2025-01-01","Balance":0}"#).is_err()
    );
    assert!(
        serde_json::from_str::<JsonTransaction>(r#"{"Date":"2025-01-01","Amount":0}"#).is_err()
    );
}

#[test]
fn json_transaction_with_minimum_keys_leaves_optional_fields_none() {
    let json = r#"{"Date":"2025-01-01","Amount":0,"Balance":0}"#;
    let jt: JsonTransaction = serde_json::from_str(json).unwrap();
    assert!(jt.id.is_none());
    assert!(jt.account_name.is_none());
    assert!(jt.description.is_none());
    assert!(jt.category_name.is_none());
    assert!(jt.currency.is_none());
    assert_eq!(jt.amount, Decimal::ZERO);
    assert_eq!(jt.balance, Decimal::ZERO);
}

#[test]
fn json_transaction_rejects_payload_missing_date() {
    let json = r#"{"Id": "tx1", "Amount": -10.0, "Balance": 0}"#;
    let result: Result<JsonTransaction, _> = serde_json::from_str(json);
    assert!(result.is_err());
}

#[test]
fn json_transaction_full_roundtrip_via_into_transaction() {
    // End-to-end smoke: parse JSON → into_transaction() → verify fields.
    // This is the path `import_transactions` takes for every record.
    let json = r#"[{
        "Id": "tx-roundtrip",
        "AccountName": "Savings",
        "Date": "2025-12-31",
        "Description": "Year-end",
        "CategoryName": "Misc",
        "Amount": 999.99,
        "Balance": 12345.67,
        "Currency": "EUR"
    }]"#;
    let jts: Vec<JsonTransaction> = serde_json::from_str(json).unwrap();
    let t = jts.into_iter().next().unwrap().into_transaction();
    assert_eq!(t.id, "tx-roundtrip");
    assert_eq!(t.account_name, "Savings");
    assert_eq!(t.date, "2025-12-31");
    assert_eq!(t.description, "Year-end");
    assert_eq!(t.category_name, "Misc");
    assert_eq!(t.amount, dec!(999.99));
    assert_eq!(t.balance, dec!(12345.67));
    assert_eq!(t.currency, "EUR");
}
