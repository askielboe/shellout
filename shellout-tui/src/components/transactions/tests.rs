
use super::*;

#[test]
fn test_new_empty() {
    let view = TransactionsView::new(0);
    assert_eq!(view.selected_index(), None);
}

#[test]
fn test_new_with_items() {
    let view = TransactionsView::new(5);
    assert_eq!(view.selected_index(), Some(0));
}

#[test]
fn test_navigate_down() {
    let mut view = TransactionsView::new(5);
    view.navigate_down();
    assert_eq!(view.selected_index(), Some(1));
    view.navigate_down();
    assert_eq!(view.selected_index(), Some(2));
}

#[test]
fn test_navigate_up() {
    let mut view = TransactionsView::new(5);
    view.navigate_down();
    view.navigate_down();
    view.navigate_up();
    assert_eq!(view.selected_index(), Some(1));
}

#[test]
fn test_navigate_at_boundaries() {
    let mut view = TransactionsView::new(3);
    view.navigate_up();
    assert_eq!(view.selected_index(), Some(0));

    view.navigate_down();
    view.navigate_down();
    view.navigate_down();
    assert_eq!(view.selected_index(), Some(2));
}

#[test]
fn test_page_navigation() {
    let mut view = TransactionsView::new(30);
    view.page_down(10);
    assert_eq!(view.selected_index(), Some(10));

    view.page_up(5);
    assert_eq!(view.selected_index(), Some(5));
}

#[test]
fn test_home_end() {
    let mut view = TransactionsView::new(20);
    view.navigate_down();
    view.navigate_down();
    view.navigate_down();

    view.home();
    assert_eq!(view.selected_index(), Some(0));

    view.end();
    assert_eq!(view.selected_index(), Some(19));
}

#[test]
fn test_update_count_shrink() {
    let mut view = TransactionsView::new(10);
    view.navigate_down();
    view.navigate_down();
    view.navigate_down();
    assert_eq!(view.selected_index(), Some(3));

    view.update_count(2);
    assert_eq!(view.selected_index(), Some(0));
}

#[test]
fn test_update_count_to_zero() {
    let mut view = TransactionsView::new(5);
    view.update_count(0);
    assert_eq!(view.selected_index(), None);
}

#[test]
fn test_update_count_keeps_selection() {
    let mut view = TransactionsView::new(10);
    view.navigate_down();
    view.navigate_down();
    assert_eq!(view.selected_index(), Some(2));

    view.update_count(20);
    assert_eq!(view.selected_index(), Some(2));
}

#[test]
fn test_visual_mode_enter_exit() {
    let mut view = TransactionsView::new(10);
    assert!(!view.is_visual_mode());

    view.enter_visual_mode();
    assert!(view.is_visual_mode());

    view.exit_visual_mode();
    assert!(!view.is_visual_mode());
}

#[test]
fn test_visual_mode_selected_range() {
    let mut view = TransactionsView::new(10);

    assert_eq!(view.selected_range(), Some((0, 0)));

    view.enter_visual_mode();
    assert_eq!(view.selected_range(), Some((0, 0)));

    view.navigate_down();
    view.navigate_down();
    assert_eq!(view.selected_range(), Some((0, 2)));

    view.exit_visual_mode();
    assert_eq!(view.selected_range(), Some((2, 2)));
}

#[test]
fn test_visual_mode_anchor_below_cursor() {
    let mut view = TransactionsView::new(10);
    view.navigate_down();
    view.navigate_down();
    view.navigate_down();
    view.enter_visual_mode();

    view.navigate_up();
    view.navigate_up();
    assert_eq!(view.selected_range(), Some((1, 3)));
}

#[test]
fn test_update_count_exits_visual_mode_on_change() {
    let mut view = TransactionsView::new(10);
    view.enter_visual_mode();
    assert!(view.is_visual_mode());

    view.update_count(5);
    assert!(!view.is_visual_mode());
}

#[test]
fn test_update_count_preserves_visual_mode_when_unchanged() {
    let mut view = TransactionsView::new(10);
    view.enter_visual_mode();
    assert!(view.is_visual_mode());

    view.update_count(10);
    assert!(view.is_visual_mode());
}

#[test]
fn test_update_count_resets_sorted_indices() {
    let mut view = TransactionsView::new(0);
    assert!(view.sorted_indices.is_empty());

    view.update_count(5);
    assert_eq!(view.sorted_indices, vec![0, 1, 2, 3, 4]);

    view.update_count(3);
    assert_eq!(view.sorted_indices, vec![0, 1, 2]);
}

#[test]
fn test_sorted_indices_valid_for_iteration_after_update_count() {
    let mut view = TransactionsView::new(0);

    view.update_count(3);

    let items = ["a", "b", "c"];
    let rendered: Vec<_> = view
        .sorted_indices
        .iter()
        .filter_map(|&idx| items.get(idx))
        .collect();

    assert_eq!(rendered.len(), 3);
}

#[test]
fn test_visual_mode_empty_list() {
    let mut view = TransactionsView::new(0);
    view.enter_visual_mode();
    assert!(!view.is_visual_mode());
    assert_eq!(view.selected_range(), None);
}

#[test]
fn test_cycle_sort_same_column_toggles_direction() {
    let mut view = TransactionsView::new(5);
    assert_eq!(view.sort_column, TransactionSortColumn::Date);
    assert!(!view.sort_ascending);

    view.cycle_sort(TransactionSortColumn::Date);
    assert_eq!(view.sort_column, TransactionSortColumn::Date);
    assert!(view.sort_ascending);

    view.cycle_sort(TransactionSortColumn::Date);
    assert!(!view.sort_ascending);
}

#[test]
fn test_cycle_sort_different_column_changes_column() {
    let mut view = TransactionsView::new(5);
    assert_eq!(view.sort_column, TransactionSortColumn::Date);

    view.cycle_sort(TransactionSortColumn::Amount);
    assert_eq!(view.sort_column, TransactionSortColumn::Amount);
    assert!(!view.sort_ascending);
}

#[test]
fn test_cycle_sort_text_columns_default_ascending() {
    let mut view = TransactionsView::new(5);

    view.cycle_sort(TransactionSortColumn::Payee);
    assert!(view.sort_ascending);

    view.cycle_sort(TransactionSortColumn::Category);
    assert!(view.sort_ascending);

    view.cycle_sort(TransactionSortColumn::Account);
    assert!(view.sort_ascending);
}

#[test]
fn test_cycle_sort_numeric_columns_default_descending() {
    let mut view = TransactionsView::new(5);

    view.cycle_sort(TransactionSortColumn::Amount);
    assert!(!view.sort_ascending);

    view.cycle_sort(TransactionSortColumn::Balance);
    assert!(!view.sort_ascending);

    view.cycle_sort(TransactionSortColumn::Date);
    assert!(!view.sort_ascending);
}

#[test]
fn test_sort_column_next_cycles_through_all() {
    let col = TransactionSortColumn::Date;
    let col = col.next();
    assert_eq!(col, TransactionSortColumn::Payee);
    let col = col.next();
    assert_eq!(col, TransactionSortColumn::Category);
    let col = col.next();
    assert_eq!(col, TransactionSortColumn::Amount);
    let col = col.next();
    assert_eq!(col, TransactionSortColumn::Balance);
    let col = col.next();
    assert_eq!(col, TransactionSortColumn::Account);
    let col = col.next();
    assert_eq!(col, TransactionSortColumn::Date);
}

#[test]
fn test_update_sorted_indices_by_date() {
    use crate::test_utils::TestTransaction;
    use rust_decimal_macros::dec;

    let t1 = TestTransaction::new()
        .id("1")
        .date("2025-01-01")
        .amount(dec!(-100))
        .build();
    let t2 = TestTransaction::new()
        .id("2")
        .date("2025-01-03")
        .amount(dec!(-200))
        .build();
    let t3 = TestTransaction::new()
        .id("3")
        .date("2025-01-02")
        .amount(dec!(-150))
        .build();

    let transactions: Vec<&Transaction> = vec![&t1, &t2, &t3];
    let mut view = TransactionsView::new(3);

    view.sort_column = TransactionSortColumn::Date;
    view.sort_ascending = true;
    view.update_sorted_indices(&transactions);
    assert_eq!(view.sorted_indices, vec![0, 2, 1]);

    view.sort_ascending = false;
    view.update_sorted_indices(&transactions);
    assert_eq!(view.sorted_indices, vec![1, 2, 0]);
}

#[test]
fn test_update_sorted_indices_by_amount() {
    use crate::test_utils::TestTransaction;
    use rust_decimal_macros::dec;

    let t1 = TestTransaction::new().id("1").amount(dec!(-100)).build();
    let t2 = TestTransaction::new().id("2").amount(dec!(-300)).build();
    let t3 = TestTransaction::new().id("3").amount(dec!(-200)).build();

    let transactions: Vec<&Transaction> = vec![&t1, &t2, &t3];
    let mut view = TransactionsView::new(3);

    view.sort_column = TransactionSortColumn::Amount;
    view.sort_ascending = true;
    view.update_sorted_indices(&transactions);
    assert_eq!(view.sorted_indices, vec![1, 2, 0]);

    view.sort_ascending = false;
    view.update_sorted_indices(&transactions);
    assert_eq!(view.sorted_indices, vec![0, 2, 1]);
}

#[test]
fn test_update_sorted_indices_by_payee_case_insensitive() {
    use crate::test_utils::TestTransaction;

    let t1 = TestTransaction::new().id("1").description("Zebra").build();
    let t2 = TestTransaction::new().id("2").description("apple").build();
    let t3 = TestTransaction::new().id("3").description("Banana").build();

    let transactions: Vec<&Transaction> = vec![&t1, &t2, &t3];
    let mut view = TransactionsView::new(3);

    view.sort_column = TransactionSortColumn::Payee;
    view.sort_ascending = true;
    view.update_sorted_indices(&transactions);
    assert_eq!(view.sorted_indices, vec![1, 2, 0]);
}

#[test]
fn test_sorted_index_returns_correct_mapping() {
    let mut view = TransactionsView::new(3);
    view.sorted_indices = vec![2, 0, 1];

    assert_eq!(view.sorted_index(0), Some(2));
    assert_eq!(view.sorted_index(1), Some(0));
    assert_eq!(view.sorted_index(2), Some(1));
    assert_eq!(view.sorted_index(3), None);
}

#[test]
fn test_find_display_row_for_filtered_pos() {
    let mut view = TransactionsView::new(3);
    view.sorted_indices = vec![2, 0, 1]; // display row 0 shows filtered[2], row 1 shows filtered[0], etc.

    // Find which display row shows filtered position 0 -> should be display row 1
    assert_eq!(view.find_display_row_for_filtered_pos(0), Some(1));
    // Find which display row shows filtered position 1 -> should be display row 2
    assert_eq!(view.find_display_row_for_filtered_pos(1), Some(2));
    // Find which display row shows filtered position 2 -> should be display row 0
    assert_eq!(view.find_display_row_for_filtered_pos(2), Some(0));
    // Filtered position 3 doesn't exist
    assert_eq!(view.find_display_row_for_filtered_pos(3), None);
}

#[test]
fn test_sorted_indices_empty_list() {
    use crate::models::Transaction;

    let transactions: Vec<&Transaction> = vec![];
    let mut view = TransactionsView::new(0);

    view.update_sorted_indices(&transactions);
    assert!(view.sorted_indices.is_empty());
}
