
use super::*;
use crate::test_utils::TestTransaction;
use rust_decimal::Decimal;

fn tx(id: &str, desc: &str, category: Option<&str>) -> Transaction {
    let mut b = TestTransaction::new()
        .id(id)
        .description(desc)
        .amount(Decimal::new(-1000, 2));
    if let Some(cat) = category {
        b = b.category(cat);
    }
    b.build()
}

#[test]
fn test_new_excludes_reference() {
    let ref_tx = tx("ref", "NETTO STORE", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO STORE 123", None),
        tx("2", "WALMART", None),
    ];
    let modal = SimilarTransactionsModal::new(&ref_tx, &all);
    assert_eq!(modal.transactions.len(), 1);
    assert_eq!(modal.transactions[0].1.id, "1");
}

#[test]
fn test_navigation() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
        tx("3", "NETTO 3", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
    assert_eq!(modal.nav.selected(), Some(0));
    modal.nav.next();
    assert_eq!(modal.nav.selected(), Some(1));
    modal.nav.next();
    assert_eq!(modal.nav.selected(), Some(2));
    modal.nav.next();
    // Clamped at end (no wrap-around)
    assert_eq!(modal.nav.selected(), Some(2));
    modal.nav.previous();
    assert_eq!(modal.nav.selected(), Some(1));
}

#[test]
fn test_selected_index() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        tx("0", "UNRELATED", None),
        ref_tx.clone(),
        tx("2", "NETTO STORE", None),
    ];
    let modal = SimilarTransactionsModal::new(&ref_tx, &all);
    assert_eq!(modal.selected_index(), Some(2));
}

#[test]
fn test_empty_when_no_similar() {
    let ref_tx = tx("ref", "UNIQUE PAYEE", None);
    let all = vec![ref_tx.clone(), tx("1", "COMPLETELY DIFFERENT", None)];
    let modal = SimilarTransactionsModal::new(&ref_tx, &all);
    assert!(modal.is_empty());
}

#[test]
fn test_update_transaction() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let mut updated = tx("1", "NETTO 1", Some("Food"));
    updated.cleared = true;

    modal.update_transaction(1, updated);

    let t = modal.selected_transaction().unwrap();
    assert_eq!(t.display_category(), "Food");
    assert!(t.cleared);
}

#[test]
fn test_update_transaction_nonexistent_index() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![ref_tx.clone(), tx("1", "NETTO 1", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let updated = tx("99", "NETTO 99", Some("Food"));
    modal.update_transaction(99, updated);

    assert_eq!(modal.transactions.len(), 1);
}

#[test]
fn test_handle_key_escape_closes() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![ref_tx.clone(), tx("1", "NETTO 1", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let result = modal.handle_key(KeyEvent::from(KeyCode::Esc), &crate::app::dummy_state());
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_handle_key_j_navigates_down() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
    assert_eq!(modal.nav.selected(), Some(0));

    let result = modal.handle_key(
        KeyEvent::from(KeyCode::Char('j')),
        &crate::app::dummy_state(),
    );
    assert!(matches!(result, ModalResult::Continue));
    assert_eq!(modal.nav.selected(), Some(1));
}

#[test]
fn test_handle_key_k_navigates_up() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
    modal.nav.next();
    assert_eq!(modal.nav.selected(), Some(1));

    let result = modal.handle_key(
        KeyEvent::from(KeyCode::Char('k')),
        &crate::app::dummy_state(),
    );
    assert!(matches!(result, ModalResult::Continue));
    assert_eq!(modal.nav.selected(), Some(0));
}

#[test]
fn test_handle_key_enter_navigates_to_transaction() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![ref_tx.clone(), tx("1", "NETTO 1", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let result = modal.handle_key(KeyEvent::from(KeyCode::Enter), &crate::app::dummy_state());
    assert!(
        matches!(result, ModalResult::Action(Action::NavigateToTransaction(ref id)) if id == "1")
    );
}

#[test]
fn test_handle_key_c_opens_category_picker() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![ref_tx.clone(), tx("1", "NETTO 1", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let result = modal.handle_key(
        KeyEvent::from(KeyCode::Char('c')),
        &crate::app::dummy_state(),
    );
    assert!(matches!(
        result,
        ModalResult::Action(Action::OpenCategoryPickerForTransaction(1))
    ));
}

#[test]
fn test_handle_key_space_toggles_cleared() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![ref_tx.clone(), tx("1", "NETTO 1", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let result = modal.handle_key(
        KeyEvent::from(KeyCode::Char(' ')),
        &crate::app::dummy_state(),
    );
    assert!(matches!(
        result,
        ModalResult::Action(Action::ToggleClearedForTransaction(1))
    ));
}

#[test]
fn test_handle_key_m_toggles_next_month() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![ref_tx.clone(), tx("1", "NETTO 1", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let result = modal.handle_key(
        KeyEvent::from(KeyCode::Char('m')),
        &crate::app::dummy_state(),
    );
    assert!(matches!(
        result,
        ModalResult::Action(Action::ToggleNextMonthForTransaction(1))
    ));
}

#[test]
fn test_handle_key_on_empty_modal() {
    let ref_tx = tx("ref", "UNIQUE", None);
    let all = vec![ref_tx.clone(), tx("1", "DIFFERENT", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
    assert!(modal.is_empty());

    let result = modal.handle_key(
        KeyEvent::from(KeyCode::Char('c')),
        &crate::app::dummy_state(),
    );
    assert!(matches!(result, ModalResult::Continue));

    let result = modal.handle_key(KeyEvent::from(KeyCode::Enter), &crate::app::dummy_state());
    assert!(matches!(result, ModalResult::Close));
}
