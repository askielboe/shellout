use super::*;
use rust_decimal_macros::dec;

fn minimal_transaction() -> JsonTransaction {
    JsonTransaction {
        id: None,
        account_name: None,
        date: "2025-03-01".into(),
        description: None,
        category_name: None,
        amount: dec!(-50),
        currency: None,
    }
}

#[test]
fn conversion_preserves_source_fields_and_initializes_local_fields() {
    let transaction = JsonTransaction {
        id: Some("tx1".into()),
        account_name: Some("Checking".into()),
        date: "2025-06-15".into(),
        description: Some("Grocery Store".into()),
        category_name: Some("Groceries".into()),
        amount: dec!(-123.45),
        currency: Some("USD".into()),
    }
    .into_transaction();

    assert_eq!(transaction.id, "tx1");
    assert_eq!(transaction.account_name, "Checking");
    assert_eq!(transaction.date, "2025-06-15");
    assert_eq!(transaction.description, "Grocery Store");
    assert_eq!(transaction.category_name, "Groceries");
    assert_eq!(transaction.amount, dec!(-123.45));
    assert_eq!(transaction.currency, "USD");
    assert_eq!(transaction.user_category, None);
    assert!(!transaction.cleared);
    assert!(!transaction.next_month);
    assert_eq!(transaction.notes, None);
}

#[test]
fn conversion_defaults_missing_source_fields() {
    let transaction = minimal_transaction().into_transaction();
    assert_eq!(transaction.account_name, "");
    assert_eq!(transaction.description, "");
    assert_eq!(transaction.category_name, "");
    assert_eq!(transaction.currency, "DKK");
}

#[test]
fn synthesized_id_has_stable_shape() {
    let first = minimal_transaction().into_transaction().id;
    let second = minimal_transaction().into_transaction().id;

    assert_eq!(first, second);
    assert!(first.starts_with("gen_"));
    assert_eq!(first.len(), 20);
    assert!(
        first[4..]
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    );
}

#[test]
fn synthesized_id_uses_only_identity_fields() {
    let base = minimal_transaction().into_transaction().id;

    let mut changed = minimal_transaction();
    changed.date = "2025-03-02".into();
    assert_ne!(changed.into_transaction().id, base);

    let mut changed = minimal_transaction();
    changed.amount = dec!(-51);
    assert_ne!(changed.into_transaction().id, base);

    let mut changed = minimal_transaction();
    changed.description = Some("Coffee".into());
    assert_ne!(changed.into_transaction().id, base);

    let mut changed = minimal_transaction();
    changed.account_name = Some("Bank".into());
    assert_ne!(changed.into_transaction().id, base);

    for mut unchanged in [minimal_transaction(), minimal_transaction()] {
        unchanged.currency = Some("USD".into());
        unchanged.category_name = Some("Food".into());
        assert_eq!(unchanged.into_transaction().id, base);
    }

    let mut empty = minimal_transaction();
    empty.description = Some(String::new());
    assert_eq!(empty.into_transaction().id, base);

    let mut empty = minimal_transaction();
    empty.account_name = Some(String::new());
    assert_eq!(empty.into_transaction().id, base);
}

#[test]
fn json_uses_pascal_case_source_fields() {
    let transaction: JsonTransaction = serde_json::from_str(
        r#"{
            "Id": "tx1",
            "AccountName": "Checking",
            "Date": "2025-01-15",
            "Description": "Coffee Shop",
            "CategoryName": "Food",
            "Amount": -45.0,
            "Currency": "DKK"
        }"#,
    )
    .unwrap();

    assert_eq!(transaction.id.as_deref(), Some("tx1"));
    assert_eq!(transaction.account_name.as_deref(), Some("Checking"));
    assert_eq!(transaction.date, "2025-01-15");
    assert_eq!(transaction.description.as_deref(), Some("Coffee Shop"));
    assert_eq!(transaction.category_name.as_deref(), Some("Food"));
    assert_eq!(transaction.amount, dec!(-45));
    assert_eq!(transaction.currency.as_deref(), Some("DKK"));
}

#[test]
fn json_requires_date_and_amount_but_accepts_null_amount() {
    let minimal: JsonTransaction =
        serde_json::from_str(r#"{"Date":"2025-01-01","Amount":null}"#).unwrap();
    assert_eq!(minimal.amount, Decimal::ZERO);
    assert_eq!(minimal.id, None);
    assert_eq!(minimal.account_name, None);
    assert_eq!(minimal.description, None);
    assert_eq!(minimal.category_name, None);
    assert_eq!(minimal.currency, None);

    assert!(serde_json::from_str::<JsonTransaction>(r#"{"Amount":0}"#).is_err());
    assert!(serde_json::from_str::<JsonTransaction>(r#"{"Date":"2025-01-01"}"#).is_err());
}

#[test]
fn json_round_trip_uses_conversion_path() {
    let mut transactions: Vec<JsonTransaction> = serde_json::from_str(
        r#"[{"Id":"tx-roundtrip","AccountName":"Savings","Date":"2025-12-31","Description":"Year-end","CategoryName":"Misc","Amount":999.99,"Currency":"EUR"}]"#,
    )
    .unwrap();
    let transaction = transactions.remove(0).into_transaction();

    assert_eq!(transaction.id, "tx-roundtrip");
    assert_eq!(transaction.account_name, "Savings");
    assert_eq!(transaction.date, "2025-12-31");
    assert_eq!(transaction.description, "Year-end");
    assert_eq!(transaction.category_name, "Misc");
    assert_eq!(transaction.amount, dec!(999.99));
    assert_eq!(transaction.currency, "EUR");
}

#[test]
fn monthly_day_zero_has_no_next_date() {
    assert_eq!(
        Recurrence::Monthly(0).calculate_next_date("2025-01-15"),
        None
    );
}
