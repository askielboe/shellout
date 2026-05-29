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

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::from(code)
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
    assert_eq!(modal.transactions[0].id, "1");
    assert_eq!(modal.global_indices, vec![1]);
}

#[test]
fn test_navigation_via_handle_key() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
        tx("3", "NETTO 3", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
    assert_eq!(modal.view.selected_index(), Some(0));

    modal.handle_key(key(KeyCode::Char('j')), &crate::app::dummy_state());
    assert_eq!(modal.view.selected_index(), Some(1));

    modal.handle_key(key(KeyCode::Char('j')), &crate::app::dummy_state());
    assert_eq!(modal.view.selected_index(), Some(2));

    modal.handle_key(key(KeyCode::Char('k')), &crate::app::dummy_state());
    assert_eq!(modal.view.selected_index(), Some(1));
}

#[test]
fn test_selected_global_indices_normal_mode() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        tx("0", "UNRELATED", None),
        ref_tx.clone(),
        tx("2", "NETTO STORE", None),
    ];
    let modal = SimilarTransactionsModal::new(&ref_tx, &all);
    // Cursor at row 0 (the only match), maps to global index 2.
    assert_eq!(modal.selected_global_indices(), vec![2]);
}

#[test]
fn test_visual_mode_selects_range() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
        tx("3", "NETTO 3", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    // Enter visual mode at row 0, move down twice → range [0,2].
    modal.handle_key(key(KeyCode::Char('v')), &crate::app::dummy_state());
    modal.handle_key(key(KeyCode::Char('j')), &crate::app::dummy_state());
    modal.handle_key(key(KeyCode::Char('j')), &crate::app::dummy_state());

    assert!(modal.is_visual_mode());
    assert_eq!(modal.selected_global_indices(), vec![1, 2, 3]);
}

#[test]
fn test_empty_when_no_similar() {
    let ref_tx = tx("ref", "UNIQUE PAYEE", None);
    let all = vec![ref_tx.clone(), tx("1", "COMPLETELY DIFFERENT", None)];
    let modal = SimilarTransactionsModal::new(&ref_tx, &all);
    assert!(modal.is_empty());
}

#[test]
fn test_refresh_from_picks_up_mutations() {
    let ref_tx = tx("ref", "NETTO", None);
    let mut all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
    assert_eq!(modal.transactions[0].display_category(), "");

    // Mutate the underlying transaction.
    all[1].user_category = Some("Food".into());
    all[1].cleared = true;
    modal.refresh_from(&all);

    assert_eq!(modal.transactions[0].display_category(), "Food");
    assert!(modal.transactions[0].cleared);
}

#[test]
fn test_handle_key_escape_closes_in_normal_mode() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![ref_tx.clone(), tx("1", "NETTO 1", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let result = modal.handle_key(key(KeyCode::Esc), &crate::app::dummy_state());
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_handle_key_escape_exits_visual_mode_without_closing() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    modal.handle_key(key(KeyCode::Char('v')), &crate::app::dummy_state());
    assert!(modal.is_visual_mode());

    let result = modal.handle_key(key(KeyCode::Esc), &crate::app::dummy_state());
    assert!(matches!(result, ModalResult::Continue));
    assert!(!modal.is_visual_mode());
}

#[test]
fn test_handle_key_enter_navigates_to_transaction() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![ref_tx.clone(), tx("1", "NETTO 1", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let result = modal.handle_key(key(KeyCode::Enter), &crate::app::dummy_state());
    assert!(
        matches!(result, ModalResult::Action(Action::NavigateToTransaction(ref id)) if id == "1")
    );
}

#[test]
fn test_c_in_normal_mode_emits_single_picker() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![ref_tx.clone(), tx("1", "NETTO 1", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let result = modal.handle_key(key(KeyCode::Char('c')), &crate::app::dummy_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::OpenCategoryPickerForTransaction(1))
    ));
}

#[test]
fn test_c_in_visual_mode_emits_bulk_picker() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    modal.handle_key(key(KeyCode::Char('v')), &crate::app::dummy_state());
    modal.handle_key(key(KeyCode::Char('j')), &crate::app::dummy_state());

    let result = modal.handle_key(key(KeyCode::Char('c')), &crate::app::dummy_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::OpenCategoryPickerBulk)
    ));
}

#[test]
fn test_space_in_normal_mode_toggles_single() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![ref_tx.clone(), tx("1", "NETTO 1", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    let result = modal.handle_key(key(KeyCode::Char(' ')), &crate::app::dummy_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::ToggleClearedForTransaction(1))
    ));
}

#[test]
fn test_space_in_visual_mode_emits_bulk() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    modal.handle_key(key(KeyCode::Char('v')), &crate::app::dummy_state());
    modal.handle_key(key(KeyCode::Char('j')), &crate::app::dummy_state());

    let result = modal.handle_key(key(KeyCode::Char(' ')), &crate::app::dummy_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::ToggleClearedBulk)
    ));
}

#[test]
fn test_m_in_visual_mode_emits_bulk() {
    let ref_tx = tx("ref", "NETTO", None);
    let all = vec![
        ref_tx.clone(),
        tx("1", "NETTO 1", None),
        tx("2", "NETTO 2", None),
    ];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);

    modal.handle_key(key(KeyCode::Char('v')), &crate::app::dummy_state());
    modal.handle_key(key(KeyCode::Char('j')), &crate::app::dummy_state());

    let result = modal.handle_key(key(KeyCode::Char('m')), &crate::app::dummy_state());
    assert!(matches!(
        result,
        ModalResult::Action(Action::ToggleNextMonthBulk)
    ));
}

#[test]
fn test_handle_key_on_empty_modal() {
    let ref_tx = tx("ref", "UNIQUE", None);
    let all = vec![ref_tx.clone(), tx("1", "DIFFERENT", None)];
    let mut modal = SimilarTransactionsModal::new(&ref_tx, &all);
    assert!(modal.is_empty());

    let result = modal.handle_key(key(KeyCode::Char('c')), &crate::app::dummy_state());
    assert!(matches!(result, ModalResult::Continue));

    let result = modal.handle_key(key(KeyCode::Enter), &crate::app::dummy_state());
    assert!(matches!(result, ModalResult::Close));
}
