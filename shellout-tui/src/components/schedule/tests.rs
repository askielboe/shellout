
use super::*;
use crate::models::Recurrence;
use rust_decimal_macros::dec;

fn create_test_schedule(id: &str, next_date: &str, amount: Decimal) -> ScheduledTransaction {
    ScheduledTransaction {
        id: id.to_string(),
        description: "Test".to_string(),
        category: "Test".to_string(),
        amount,
        currency: "DKK".to_string(),
        recurrence: Recurrence::Once,
        next_date: next_date.to_string(),
        created_at: "2025-01-01".to_string(),
    }
}

fn create_schedule_with_recurrence(
    id: &str,
    amount: Decimal,
    recurrence: Recurrence,
) -> ScheduledTransaction {
    ScheduledTransaction {
        id: id.to_string(),
        description: "Test".to_string(),
        category: "Test".to_string(),
        amount,
        currency: "DKK".to_string(),
        recurrence,
        next_date: "2025-01-15".to_string(),
        created_at: "2025-01-01".to_string(),
    }
}

#[test]
fn test_monthly_sum_empty() {
    let view = ScheduleView::new(vec![]);
    assert_eq!(view.monthly_sum(), dec!(0));
}

#[test]
fn test_monthly_sum_with_monthly_recurrence() {
    let schedules = vec![
        create_schedule_with_recurrence("1", dec!(-100), Recurrence::Monthly(15)),
        create_schedule_with_recurrence("2", dec!(-200), Recurrence::Monthly(1)),
    ];
    let view = ScheduleView::new(schedules);
    assert_eq!(view.monthly_sum(), dec!(-300));
}

#[test]
fn test_monthly_sum_with_mixed_recurrences() {
    let schedules = vec![
        create_schedule_with_recurrence("1", dec!(-120), Recurrence::Monthly(15)),
        create_schedule_with_recurrence("2", dec!(-1200), Recurrence::Yearly),
    ];
    let view = ScheduleView::new(schedules);
    let sum = view.monthly_sum().round_dp(2);
    assert_eq!(sum, dec!(-220));
}

#[test]
fn test_monthly_sum_with_once_recurrence() {
    let schedules = vec![
        create_schedule_with_recurrence("1", dec!(-100), Recurrence::Once),
        create_schedule_with_recurrence("2", dec!(-200), Recurrence::Monthly(15)),
    ];
    let view = ScheduleView::new(schedules);
    assert_eq!(view.monthly_sum(), dec!(-200));
}

#[test]
fn test_schedule_view_initialization() {
    let schedules = vec![
        create_test_schedule("1", "2025-01-15", dec!(-100)),
        create_test_schedule("2", "2025-02-15", dec!(-200)),
    ];

    let view = ScheduleView::new(schedules);

    assert_eq!(view.schedules.len(), 2);
    assert_eq!(view.nav.selected(), Some(0));
}

#[test]
fn test_schedule_view_empty() {
    let view = ScheduleView::new(vec![]);

    assert_eq!(view.schedules.len(), 0);
    assert_eq!(view.nav.selected(), None);
}

#[test]
fn test_schedule_view_navigation() {
    let schedules = vec![
        create_test_schedule("1", "2025-01-15", dec!(-100)),
        create_test_schedule("2", "2025-02-15", dec!(-200)),
        create_test_schedule("3", "2025-03-15", dec!(-300)),
    ];

    let mut view = ScheduleView::new(schedules);

    assert_eq!(view.nav.selected(), Some(0));

    view.next();
    assert_eq!(view.nav.selected(), Some(1));

    view.next();
    assert_eq!(view.nav.selected(), Some(2));

    view.next();
    assert_eq!(view.nav.selected(), Some(2));

    view.previous();
    assert_eq!(view.nav.selected(), Some(1));

    view.previous();
    assert_eq!(view.nav.selected(), Some(0));

    view.previous();
    assert_eq!(view.nav.selected(), Some(0));
}

#[test]
fn test_toggle_section() {
    let schedules = vec![create_test_schedule("1", "2025-01-15", dec!(-100))];
    let mut view = ScheduleView::new(schedules);
    view.set_suggestions(vec![create_test_suggestion("s1", "Netflix")], vec![]);

    assert_eq!(view.section, ScheduleSection::Schedules);

    view.toggle_section();
    assert_eq!(view.section, ScheduleSection::Suggestions);
    assert_eq!(view.suggestions_nav.selected(), Some(0));

    view.toggle_section();
    assert_eq!(view.section, ScheduleSection::Schedules);
}

#[test]
fn test_toggle_section_no_suggestions() {
    let schedules = vec![create_test_schedule("1", "2025-01-15", dec!(-100))];
    let mut view = ScheduleView::new(schedules);

    assert_eq!(view.section, ScheduleSection::Schedules);
    view.toggle_section();
    assert_eq!(view.section, ScheduleSection::Schedules);
}

#[test]
fn test_toggle_section_no_schedules() {
    let mut view = ScheduleView::new(vec![]);
    view.set_suggestions(vec![create_test_suggestion("s1", "Netflix")], vec![]);
    view.section = ScheduleSection::Suggestions;
    view.suggestions_nav.select(Some(0));

    view.toggle_section();
    assert_eq!(view.section, ScheduleSection::Suggestions);
}

#[test]
fn test_schedule_view_delete() {
    let schedules = vec![
        create_test_schedule("1", "2025-01-15", dec!(-100)),
        create_test_schedule("2", "2025-02-15", dec!(-200)),
        create_test_schedule("3", "2025-03-15", dec!(-300)),
    ];

    let mut view = ScheduleView::new(schedules);
    view.next();
    assert_eq!(view.nav.selected(), Some(1));

    let deleted_id = view.delete_selected();
    assert_eq!(deleted_id, Some("2".to_string()));
    assert_eq!(view.schedules.len(), 2);
    assert_eq!(view.nav.selected(), Some(1));
    assert_eq!(view.schedules[1].id, "3");
}

#[test]
fn test_schedule_view_delete_last() {
    let schedules = vec![
        create_test_schedule("1", "2025-01-15", dec!(-100)),
        create_test_schedule("2", "2025-02-15", dec!(-200)),
    ];

    let mut view = ScheduleView::new(schedules);
    view.next();
    assert_eq!(view.nav.selected(), Some(1));

    let deleted_id = view.delete_selected();
    assert_eq!(deleted_id, Some("2".to_string()));
    assert_eq!(view.schedules.len(), 1);
    assert_eq!(view.nav.selected(), Some(0));
}

#[test]
fn test_schedule_view_add_maintains_order() {
    let schedules = vec![
        create_test_schedule("1", "2025-01-15", dec!(-100)),
        create_test_schedule("3", "2025-03-15", dec!(-300)),
    ];

    let mut view = ScheduleView::new(schedules);
    view.add(create_test_schedule("2", "2025-02-15", dec!(-200)));

    assert_eq!(view.schedules.len(), 3);
    assert_eq!(view.schedules[0].id, "1");
    assert_eq!(view.schedules[1].id, "2");
    assert_eq!(view.schedules[2].id, "3");
    assert_eq!(view.nav.selected(), Some(1));
}

fn create_test_suggestion(id: &str, description: &str) -> RecurringSuggestion {
    RecurringSuggestion {
        id: id.to_string(),
        description: description.to_string(),
        category: "Test".to_string(),
        mean_amount: dec!(-100),
        amount_variance_pct: 0.0,
        recurrence: Recurrence::Monthly(15),
        next_date: "2025-02-15".to_string(),
        confidence: 850,
    }
}

#[test]
fn test_set_suggestions_with_ignored() {
    let mut view = ScheduleView::new(vec![]);
    let suggestions = vec![create_test_suggestion("1", "Netflix")];
    let ignored = vec![create_test_suggestion("2", "Spotify")];

    view.set_suggestions(suggestions, ignored);

    assert_eq!(view.suggestions.len(), 1);
    assert_eq!(view.ignored_suggestions.len(), 1);
    assert_eq!(view.total_suggestion_rows(), 3);
}

#[test]
fn test_total_suggestion_rows_empty() {
    let view = ScheduleView::new(vec![]);
    assert_eq!(view.total_suggestion_rows(), 0);
}

#[test]
fn test_total_suggestion_rows_only_active() {
    let mut view = ScheduleView::new(vec![]);
    view.set_suggestions(
        vec![
            create_test_suggestion("1", "A"),
            create_test_suggestion("2", "B"),
        ],
        vec![],
    );
    assert_eq!(view.total_suggestion_rows(), 2);
}

#[test]
fn test_total_suggestion_rows_with_ignored() {
    let mut view = ScheduleView::new(vec![]);
    view.set_suggestions(
        vec![create_test_suggestion("1", "A")],
        vec![create_test_suggestion("2", "B")],
    );
    assert_eq!(view.total_suggestion_rows(), 3);
}

#[test]
fn test_suggestion_at_index_active() {
    let mut view = ScheduleView::new(vec![]);
    view.set_suggestions(
        vec![create_test_suggestion("1", "Netflix")],
        vec![create_test_suggestion("2", "Spotify")],
    );

    let (suggestion, is_ignored) = view.suggestion_at_index(0).unwrap();
    assert_eq!(suggestion.description, "Netflix");
    assert!(!is_ignored);
}

#[test]
fn test_suggestion_at_index_ignored() {
    let mut view = ScheduleView::new(vec![]);
    view.set_suggestions(
        vec![create_test_suggestion("1", "Netflix")],
        vec![create_test_suggestion("2", "Spotify")],
    );

    let (suggestion, is_ignored) = view.suggestion_at_index(2).unwrap();
    assert_eq!(suggestion.description, "Spotify");
    assert!(is_ignored);
}

#[test]
fn test_suggestion_at_index_header_returns_none() {
    let mut view = ScheduleView::new(vec![]);
    view.set_suggestions(
        vec![create_test_suggestion("1", "Netflix")],
        vec![create_test_suggestion("2", "Spotify")],
    );

    assert!(view.suggestion_at_index(1).is_none());
}

#[test]
fn test_ignore_selected_suggestion_moves_to_ignored() {
    let mut view = ScheduleView::new(vec![]);
    view.set_suggestions(
        vec![
            create_test_suggestion("1", "Netflix"),
            create_test_suggestion("2", "Spotify"),
        ],
        vec![],
    );
    view.section = ScheduleSection::Suggestions;
    view.suggestions_nav.select(Some(0));

    let id = view.ignore_selected_suggestion();

    assert_eq!(id, Some("1".to_string()));
    assert_eq!(view.suggestions.len(), 1);
    assert_eq!(view.ignored_suggestions.len(), 1);
    assert_eq!(view.ignored_suggestions[0].description, "Netflix");
}

#[test]
fn test_selected_suggestion_returns_active() {
    let mut view = ScheduleView::new(vec![]);
    view.set_suggestions(
        vec![create_test_suggestion("1", "Netflix")],
        vec![create_test_suggestion("2", "Spotify")],
    );
    view.section = ScheduleSection::Suggestions;
    view.suggestions_nav.select(Some(0));

    let suggestion = view.selected_suggestion().unwrap();
    assert_eq!(suggestion.description, "Netflix");
}

#[test]
fn test_selected_suggestion_returns_ignored() {
    let mut view = ScheduleView::new(vec![]);
    view.set_suggestions(
        vec![create_test_suggestion("1", "Netflix")],
        vec![create_test_suggestion("2", "Spotify")],
    );
    view.section = ScheduleSection::Suggestions;
    view.suggestions_nav.select(Some(2));

    let suggestion = view.selected_suggestion().unwrap();
    assert_eq!(suggestion.description, "Spotify");
}

fn create_schedule_with_details(
    id: &str,
    next_date: &str,
    description: &str,
    category: &str,
    amount: Decimal,
    recurrence: Recurrence,
) -> ScheduledTransaction {
    ScheduledTransaction {
        id: id.to_string(),
        description: description.to_string(),
        category: category.to_string(),
        amount,
        currency: "DKK".to_string(),
        recurrence,
        next_date: next_date.to_string(),
        created_at: "2025-01-01".to_string(),
    }
}

#[test]
fn test_update_filter_preserves_selection_when_clearing() {
    let schedules = vec![
        create_schedule_with_details(
            "1",
            "2025-02-01",
            "Rent",
            "Housing",
            dec!(1000),
            Recurrence::Monthly(1),
        ),
        create_schedule_with_details(
            "2",
            "2025-02-01",
            "Netflix",
            "Entertainment",
            dec!(100),
            Recurrence::Monthly(1),
        ),
        create_schedule_with_details(
            "3",
            "2025-02-01",
            "Spotify",
            "Entertainment",
            dec!(50),
            Recurrence::Monthly(1),
        ),
    ];
    let mut view = ScheduleView::new(schedules);

    // Select Netflix (index 1)
    view.nav.select(Some(1));
    let selected_before = view.nav.selected();

    // Apply a filter that includes Netflix
    view.filter.activate();
    view.filter.input.text = "Netflix".to_string();
    view.update_filter();

    // Clear the filter
    view.filter.deactivate();
    view.update_filter();

    // Selection should be preserved
    assert_eq!(view.nav.selected(), selected_before);
}

#[test]
fn test_cycle_sort_same_column_toggles_direction() {
    let mut view = ScheduleView::new(vec![]);
    assert_eq!(view.sort_column, ScheduleSortColumn::NextDate);
    assert!(view.sort_ascending);

    view.cycle_sort(ScheduleSortColumn::NextDate);
    assert_eq!(view.sort_column, ScheduleSortColumn::NextDate);
    assert!(!view.sort_ascending);

    view.cycle_sort(ScheduleSortColumn::NextDate);
    assert!(view.sort_ascending);
}

#[test]
fn test_cycle_sort_different_column_changes_column() {
    let mut view = ScheduleView::new(vec![]);
    assert_eq!(view.sort_column, ScheduleSortColumn::NextDate);

    view.cycle_sort(ScheduleSortColumn::Amount);
    assert_eq!(view.sort_column, ScheduleSortColumn::Amount);
    assert!(!view.sort_ascending);
}

#[test]
fn test_cycle_sort_text_columns_default_ascending() {
    let mut view = ScheduleView::new(vec![]);

    view.cycle_sort(ScheduleSortColumn::Payee);
    assert!(view.sort_ascending);

    view.cycle_sort(ScheduleSortColumn::Category);
    assert!(view.sort_ascending);

    view.cycle_sort(ScheduleSortColumn::NextDate);
    assert!(view.sort_ascending);
}

#[test]
fn test_cycle_sort_numeric_columns_default_descending() {
    let mut view = ScheduleView::new(vec![]);

    view.cycle_sort(ScheduleSortColumn::Amount);
    assert!(!view.sort_ascending);

    view.cycle_sort(ScheduleSortColumn::Recurrence);
    assert!(!view.sort_ascending);
}

#[test]
fn test_sort_column_next_cycles_through_all() {
    let col = ScheduleSortColumn::NextDate;
    let col = col.next();
    assert_eq!(col, ScheduleSortColumn::Payee);
    let col = col.next();
    assert_eq!(col, ScheduleSortColumn::Category);
    let col = col.next();
    assert_eq!(col, ScheduleSortColumn::Amount);
    let col = col.next();
    assert_eq!(col, ScheduleSortColumn::Recurrence);
    let col = col.next();
    assert_eq!(col, ScheduleSortColumn::NextDate);
}

#[test]
fn test_apply_sort_by_next_date() {
    let schedules = vec![
        create_test_schedule("1", "2025-01-15", dec!(-100)),
        create_test_schedule("2", "2025-01-05", dec!(-200)),
        create_test_schedule("3", "2025-01-10", dec!(-150)),
    ];

    let mut view = ScheduleView::new(schedules);
    view.sort_column = ScheduleSortColumn::NextDate;
    view.sort_ascending = true;
    view.apply_sort();

    assert_eq!(view.schedules[0].next_date, "2025-01-05");
    assert_eq!(view.schedules[1].next_date, "2025-01-10");
    assert_eq!(view.schedules[2].next_date, "2025-01-15");
}

#[test]
fn test_apply_sort_by_amount() {
    let schedules = vec![
        create_test_schedule("1", "2025-01-15", dec!(-100)),
        create_test_schedule("2", "2025-01-15", dec!(-300)),
        create_test_schedule("3", "2025-01-15", dec!(-200)),
    ];

    let mut view = ScheduleView::new(schedules);
    view.sort_column = ScheduleSortColumn::Amount;
    view.sort_ascending = true;
    view.apply_sort();

    assert_eq!(view.schedules[0].amount, dec!(-300));
    assert_eq!(view.schedules[1].amount, dec!(-200));
    assert_eq!(view.schedules[2].amount, dec!(-100));
}

#[test]
fn test_apply_sort_by_payee_case_insensitive() {
    let schedules = vec![
        create_schedule_with_details(
            "1",
            "2025-01-15",
            "Zebra",
            "Test",
            dec!(-100),
            Recurrence::Once,
        ),
        create_schedule_with_details(
            "2",
            "2025-01-15",
            "apple",
            "Test",
            dec!(-100),
            Recurrence::Once,
        ),
        create_schedule_with_details(
            "3",
            "2025-01-15",
            "Banana",
            "Test",
            dec!(-100),
            Recurrence::Once,
        ),
    ];

    let mut view = ScheduleView::new(schedules);
    view.sort_column = ScheduleSortColumn::Payee;
    view.sort_ascending = true;
    view.apply_sort();

    assert_eq!(view.schedules[0].description, "apple");
    assert_eq!(view.schedules[1].description, "Banana");
    assert_eq!(view.schedules[2].description, "Zebra");
}

#[test]
fn test_apply_sort_descending() {
    let schedules = vec![
        create_test_schedule("1", "2025-01-05", dec!(-100)),
        create_test_schedule("2", "2025-01-15", dec!(-200)),
        create_test_schedule("3", "2025-01-10", dec!(-150)),
    ];

    let mut view = ScheduleView::new(schedules);
    view.sort_column = ScheduleSortColumn::NextDate;
    view.sort_ascending = false;
    view.apply_sort();

    assert_eq!(view.schedules[0].next_date, "2025-01-15");
    assert_eq!(view.schedules[1].next_date, "2025-01-10");
    assert_eq!(view.schedules[2].next_date, "2025-01-05");
}

#[test]
fn test_refresh_preserves_sort() {
    let schedules = vec![
        create_test_schedule("1", "2025-01-15", dec!(-100)),
        create_test_schedule("2", "2025-01-05", dec!(-200)),
    ];

    let mut view = ScheduleView::new(schedules);
    view.sort_column = ScheduleSortColumn::NextDate;
    view.sort_ascending = true;
    view.apply_sort();

    let new_schedules = vec![
        create_test_schedule("3", "2025-01-20", dec!(-300)),
        create_test_schedule("4", "2025-01-01", dec!(-400)),
    ];

    view.refresh(new_schedules);

    assert_eq!(view.schedules[0].next_date, "2025-01-01");
    assert_eq!(view.schedules[1].next_date, "2025-01-20");
}

#[test]
fn test_add_applies_sort() {
    let schedules = vec![
        create_test_schedule("1", "2025-01-05", dec!(-100)),
        create_test_schedule("2", "2025-01-15", dec!(-200)),
    ];

    let mut view = ScheduleView::new(schedules);
    view.sort_column = ScheduleSortColumn::NextDate;
    view.sort_ascending = true;
    view.apply_sort();

    view.add(create_test_schedule("3", "2025-01-10", dec!(-150)));

    assert_eq!(view.schedules[0].next_date, "2025-01-05");
    assert_eq!(view.schedules[1].next_date, "2025-01-10");
    assert_eq!(view.schedules[2].next_date, "2025-01-15");
    assert_eq!(view.nav.selected(), Some(1));
}
