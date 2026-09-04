use super::*;
use crate::test_utils::{key, test_state};

#[test]
fn test_new_creates_empty_form() {
    let modal = ScheduleEditorModal::new(vec!["Food".into()], vec![]);
    assert!(modal.id.is_none());
    assert!(modal.description.is_empty());
    assert!(modal.amount.text.is_empty());
    assert_eq!(modal.recurrence_picker.input.text, "Once");
    assert_eq!(modal.field_focus, ScheduleField::Description);
}

#[test]
fn test_escape_closes() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    let result = modal.handle_key(key(KeyCode::Esc), &test_state());
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_tab_moves_to_next_field() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    assert_eq!(modal.field_focus, ScheduleField::Description);

    modal.handle_key(key(KeyCode::Tab), &test_state());
    assert_eq!(modal.field_focus, ScheduleField::Category);

    modal.handle_key(key(KeyCode::Tab), &test_state());
    assert_eq!(modal.field_focus, ScheduleField::Amount);

    modal.handle_key(key(KeyCode::Tab), &test_state());
    assert_eq!(modal.field_focus, ScheduleField::Recurrence);

    modal.handle_key(key(KeyCode::Tab), &test_state());
    assert_eq!(modal.field_focus, ScheduleField::NextDate);

    modal.handle_key(key(KeyCode::Tab), &test_state());
    assert_eq!(modal.field_focus, ScheduleField::Description);
}

#[test]
fn test_backtab_moves_to_prev_field() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.handle_key(key(KeyCode::BackTab), &test_state());
    assert_eq!(modal.field_focus, ScheduleField::NextDate);
}

#[test]
fn test_typing_in_description() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.handle_key(key(KeyCode::Char('R')), &test_state());
    modal.handle_key(key(KeyCode::Char('e')), &test_state());
    modal.handle_key(key(KeyCode::Char('n')), &test_state());
    modal.handle_key(key(KeyCode::Char('t')), &test_state());

    assert_eq!(modal.description, "Rent");
}

#[test]
fn test_typing_in_amount() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.field_focus = ScheduleField::Amount;
    modal.amount.cursor_pos = 0;

    modal.handle_key(key(KeyCode::Char('1')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());
    modal.handle_key(key(KeyCode::Char('.')), &test_state());
    modal.handle_key(key(KeyCode::Char('5')), &test_state());
    modal.handle_key(key(KeyCode::Char('0')), &test_state());

    assert_eq!(modal.amount.text, "100.50");
}

#[test]
fn test_amount_rejects_letters() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.field_focus = ScheduleField::Amount;
    modal.amount.cursor_pos = 0;

    modal.handle_key(key(KeyCode::Char('a')), &test_state());
    modal.handle_key(key(KeyCode::Char('b')), &test_state());

    assert!(modal.amount.text.is_empty());
}

#[test]
fn test_backspace_removes_char() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.payee_picker.input.text = "Test".into();
    modal.payee_picker.input.cursor_pos = 4;
    modal.description = "Test".into();

    modal.handle_key(key(KeyCode::Backspace), &test_state());
    assert_eq!(modal.payee_picker.input.text, "Tes");
}

#[test]
fn test_enter_on_recurrence_moves_to_next_field() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.field_focus = ScheduleField::Recurrence;

    modal.handle_key(key(KeyCode::Enter), &test_state());
    assert_eq!(modal.field_focus, ScheduleField::NextDate);
}

#[test]
fn test_recurrence_picker_navigation() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.field_focus = ScheduleField::Recurrence;

    modal.handle_key(key(KeyCode::Down), &test_state());
    assert_eq!(modal.recurrence_picker.list_state.selected(), Some(1));

    modal.handle_key(key(KeyCode::Up), &test_state());
    assert_eq!(modal.recurrence_picker.list_state.selected(), Some(0));
}

#[test]
fn test_recurrence_picker_select() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.field_focus = ScheduleField::Recurrence;
    modal.recurrence_picker.list_state.select(Some(1));

    modal.handle_key(key(KeyCode::Enter), &test_state());
    assert_eq!(modal.recurrence_picker.input.text, "Weekly");
    assert_eq!(modal.field_focus, ScheduleField::NextDate);
}

#[test]
fn test_recurrence_escape_closes() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.field_focus = ScheduleField::Recurrence;

    let result = modal.handle_key(key(KeyCode::Esc), &test_state());
    assert!(matches!(result, ModalResult::Close));
}

#[test]
fn test_enter_saves_schedule() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.description = "Rent".into();
    modal.payee_picker.input.text = "Rent".into();
    modal.amount = TextInput::with_text("1000".into());
    modal.field_focus = ScheduleField::NextDate;

    let result = modal.handle_key(key(KeyCode::Enter), &test_state());
    assert!(matches!(result, ModalResult::Action(Action::SaveSchedule)));
}

#[test]
fn test_to_scheduled_transaction_valid() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.description = "Rent".into();
    modal.category = "Housing".into();
    modal.amount = TextInput::with_text("1000.00".into());
    modal.next_date = TextInput::with_text("2025-01-15".into());
    modal.recurrence_picker = init_recurrence_picker(Recurrence::Monthly(15));

    let schedule = modal.to_scheduled_transaction();
    assert!(schedule.is_some());

    let s = schedule.unwrap();
    assert_eq!(s.description, "Rent");
    assert_eq!(s.category, "Housing");
    assert_eq!(s.amount.to_string(), "1000.00");
    assert!(matches!(s.recurrence, Recurrence::Monthly(_)));
}

#[test]
fn test_to_scheduled_transaction_monthly_uses_next_date_day() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.description = "Rent".into();
    modal.amount = TextInput::with_text("1000.00".into());
    modal.next_date = TextInput::with_text("2025-01-20".into());
    modal.recurrence_picker = init_recurrence_picker(Recurrence::Monthly(1));

    let schedule = modal.to_scheduled_transaction().unwrap();
    assert!(matches!(schedule.recurrence, Recurrence::Monthly(20)));
}

#[test]
fn test_to_scheduled_transaction_invalid_amount() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.description = "Rent".into();
    modal.amount = TextInput::with_text("invalid".into());

    assert!(modal.to_scheduled_transaction().is_none());
}

#[test]
fn test_to_scheduled_transaction_invalid_date() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.description = "Rent".into();
    modal.amount = TextInput::with_text("1000.00".into());
    modal.next_date = TextInput::with_text("invalid".into());

    assert!(modal.to_scheduled_transaction().is_none());
}

#[test]
fn test_to_scheduled_transaction_normalizes_date() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.description = "Rent".into();
    modal.category = "Housing".into();
    modal.amount = TextInput::with_text("1000.00".into());
    modal.next_date = TextInput::with_text("2026-6-1".into());

    let schedule = modal.to_scheduled_transaction().unwrap();
    assert_eq!(schedule.next_date, "2026-06-01");
}

#[test]
fn test_cursor_movement() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.payee_picker.input.text = "Test".into();
    modal.payee_picker.input.cursor_pos = 2;

    modal.handle_key(key(KeyCode::Left), &test_state());
    assert_eq!(modal.payee_picker.input.cursor_pos, 1);

    modal.handle_key(key(KeyCode::Right), &test_state());
    assert_eq!(modal.payee_picker.input.cursor_pos, 2);
}

#[test]
fn test_cursor_boundaries() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.payee_picker.input.text = "Hi".into();
    modal.payee_picker.input.cursor_pos = 0;

    modal.handle_key(key(KeyCode::Left), &test_state());
    assert_eq!(modal.payee_picker.input.cursor_pos, 0);

    modal.payee_picker.input.cursor_pos = 2;
    modal.handle_key(key(KeyCode::Right), &test_state());
    assert_eq!(modal.payee_picker.input.cursor_pos, 2);
}

#[test]
fn test_enter_on_category_fills_selected() {
    let mut modal = ScheduleEditorModal::new(vec!["Food".into(), "Transport".into()], vec![]);
    modal.field_focus = ScheduleField::Category;
    modal.category_picker.input.text = "fo".into();
    modal.category_picker.update_filter();
    modal.category_picker.list_state.select(Some(0));

    modal.handle_key(key(KeyCode::Enter), &test_state());

    assert_eq!(modal.category, "Food");
    assert_eq!(modal.category_picker.input.text, "Food");
    assert_eq!(modal.field_focus, ScheduleField::Amount);
}

#[test]
fn test_enter_on_category_keeps_custom_input() {
    let mut modal = ScheduleEditorModal::new(vec!["Food".into(), "Transport".into()], vec![]);
    modal.field_focus = ScheduleField::Category;
    modal.category_picker.input.text = "Custom Category".into();
    modal.category_picker.update_filter();

    modal.handle_key(key(KeyCode::Enter), &test_state());

    assert_eq!(modal.category, "Custom Category");
    assert_eq!(modal.category_picker.input.text, "Custom Category");
    assert_eq!(modal.field_focus, ScheduleField::Amount);
}

#[test]
fn test_unicode_input_in_description() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.handle_key(key(KeyCode::Char('ø')), &test_state());
    modal.handle_key(key(KeyCode::Char('l')), &test_state());
    assert_eq!(modal.payee_picker.input.text, "øl");
    assert_eq!(modal.payee_picker.input.cursor_pos, 2);
}

#[test]
fn test_unicode_backspace_in_description() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.payee_picker.input.text = "æøå".into();
    modal.payee_picker.input.cursor_pos = 3;
    modal.handle_key(key(KeyCode::Backspace), &test_state());
    assert_eq!(modal.payee_picker.input.text, "æø");
    assert_eq!(modal.payee_picker.input.cursor_pos, 2);
}

#[test]
fn test_unicode_cursor_insert_middle() {
    let mut modal = ScheduleEditorModal::new(vec![], vec![]);
    modal.payee_picker.input.text = "æå".into();
    modal.payee_picker.input.cursor_pos = 1;
    modal.handle_key(key(KeyCode::Char('ø')), &test_state());
    assert_eq!(modal.payee_picker.input.text, "æøå");
    assert_eq!(modal.payee_picker.input.cursor_pos, 2);
}

#[test]
fn test_from_transaction_populates_fields() {
    use crate::test_utils::TestTransaction;
    use rust_decimal_macros::dec;

    let transaction = TestTransaction::new()
        .description("Netflix")
        .category("Entertainment")
        .amount(dec!(-15.99))
        .date("2025-01-15")
        .currency("USD")
        .build();

    let modal = ScheduleEditorModal::from_transaction(&transaction, vec!["Food".into()], vec![]);

    assert!(modal.id.is_none());
    assert_eq!(modal.description, "Netflix");
    assert_eq!(modal.payee_picker.input.text, "Netflix");
    assert_eq!(modal.category, "Entertainment");
    assert_eq!(modal.amount.text, "-15.99");
    assert_eq!(modal.currency, "USD");
    assert_eq!(modal.next_date.text, "2025-01-15");
    assert_eq!(modal.recurrence_picker.input.text, "Monthly");
}

#[test]
fn test_from_transaction_uses_user_category() {
    use crate::test_utils::TestTransaction;
    use rust_decimal_macros::dec;

    let transaction = TestTransaction::new()
        .description("Store")
        .category("original")
        .user_category("Groceries")
        .amount(dec!(-50.00))
        .date("2025-01-10")
        .build();

    let modal = ScheduleEditorModal::from_transaction(&transaction, vec![], vec![]);

    assert_eq!(modal.category, "Groceries");
}

#[test]
fn test_from_transaction_handles_datetime_format() {
    use crate::test_utils::TestTransaction;
    use rust_decimal_macros::dec;

    let transaction = TestTransaction::new()
        .description("Payment")
        .amount(dec!(-100.00))
        .date("2025-01-20T14:30:00")
        .build();

    let modal = ScheduleEditorModal::from_transaction(&transaction, vec![], vec![]);

    assert_eq!(modal.next_date.text, "2025-01-20");
    assert_eq!(modal.recurrence_picker.input.text, "Monthly");
}

#[test]
fn test_from_schedule_preserves_unedited_fuzzy_values() {
    let schedule = ScheduledTransaction {
        id: "schedule-1".into(),
        description: "fo".into(),
        category: "tr".into(),
        amount: "-42.50".parse().unwrap(),
        currency: "EUR".into(),
        recurrence: Recurrence::Biweekly,
        next_date: "2026-09-12".into(),
        created_at: "2026-09-01 12:00:00".into(),
    };

    let modal = ScheduleEditorModal::from_schedule(
        &schedule,
        vec!["Transport".into()],
        vec!["Food".into()],
    );
    let saved = modal.to_scheduled_transaction().unwrap();

    assert_eq!(saved.id, schedule.id);
    assert_eq!(saved.description, "fo");
    assert_eq!(saved.category, "tr");
    assert_eq!(saved.amount, schedule.amount);
    assert_eq!(saved.currency, schedule.currency);
    assert_eq!(saved.recurrence, schedule.recurrence);
    assert_eq!(saved.next_date, schedule.next_date);
}

#[test]
fn test_from_suggestion_populates_fields() {
    let suggestion = RecurringSuggestion {
        id: "suggestion-1".into(),
        description: "Rent".into(),
        category: "Housing".into(),
        mean_amount: "-1200.25".parse().unwrap(),
        amount_variance_pct: 0.0,
        recurrence: Recurrence::Monthly(1),
        next_date: "2026-10-01".into(),
        confidence: 900,
    };

    let modal = ScheduleEditorModal::from_suggestion(&suggestion, vec![], vec![]);

    assert!(modal.id.is_none());
    assert_eq!(modal.description, suggestion.description);
    assert_eq!(modal.category, suggestion.category);
    assert_eq!(modal.amount.text, "-1200.25");
    assert_eq!(modal.currency, "DKK");
    assert_eq!(modal.recurrence_picker.input.text, "Monthly");
    assert_eq!(modal.next_date.text, suggestion.next_date);
}

#[test]
fn test_arrow_selections_are_saved_without_enter() {
    let mut modal = ScheduleEditorModal::new(
        vec!["Food".into(), "Fuel".into()],
        vec!["Foo".into(), "Bar".into()],
    );

    modal.handle_key(key(KeyCode::Down), &test_state());
    modal.handle_key(key(KeyCode::Tab), &test_state());
    modal.handle_key(key(KeyCode::Down), &test_state());
    modal.handle_key(key(KeyCode::Tab), &test_state());
    modal.amount = TextInput::with_text("10".into());
    modal.handle_key(key(KeyCode::Tab), &test_state());
    modal.handle_key(key(KeyCode::Down), &test_state());
    modal.next_date = TextInput::with_text("2026-09-12".into());

    let saved = modal.to_scheduled_transaction().unwrap();
    assert_eq!(saved.description, "Bar");
    assert_eq!(saved.category, "Fuel");
    assert_eq!(saved.recurrence, Recurrence::Weekly);
}
