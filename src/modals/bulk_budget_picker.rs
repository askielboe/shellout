use ratatui::style::Color;

use crate::action::{Action, BulkBudgetOption};

use super::OptionPickerModal;

const OPTIONS: &[&str] = &[
    "Assigned Last Month",
    "Average Assigned",
    "Needed",
    "Net",
];

const VALUES: [BulkBudgetOption; 4] = [
    BulkBudgetOption::AssignedLastMonth,
    BulkBudgetOption::AverageAssigned,
    BulkBudgetOption::Needed,
    BulkBudgetOption::Net,
];

pub type BulkBudgetPickerModal = OptionPickerModal<fn(usize) -> Action>;

pub fn new() -> BulkBudgetPickerModal {
    OptionPickerModal::new(
        OPTIONS,
        " Bulk Budget ".to_string(),
        Color::Green,
        32,
        8,
        " j/k: select | 1-4: quick select | Enter: confirm | Esc: cancel",
        |i| Action::ApplyBulkBudget(VALUES[i]),
    )
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use super::*;
    use crate::modals::{Modal, ModalResult};
    use crate::test_utils::{key, test_state};

    #[test]
    fn test_new_starts_at_first_option() {
        let modal = new();
        assert_eq!(modal.selected(), 0);
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = new();
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_j_moves_down() {
        let mut modal = new();
        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert_eq!(modal.selected(), 1);
    }

    #[test]
    fn test_k_moves_up() {
        let mut modal = new();
        modal.set_selected(1);
        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert_eq!(modal.selected(), 0);
    }

    #[test]
    fn test_k_at_top_stays_at_zero() {
        let mut modal = new();
        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert_eq!(modal.selected(), 0);
    }

    #[test]
    fn test_j_at_bottom_stays_at_last() {
        let mut modal = new();
        modal.set_selected(3);
        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert_eq!(modal.selected(), 3);
    }

    #[test]
    fn test_enter_returns_selected_action() {
        let mut modal = new();
        modal.set_selected(1);
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AverageAssigned))
        ));
    }

    #[test]
    fn test_number_keys_quick_select() {
        let mut modal = new();

        let result = modal.handle_key(key(KeyCode::Char('1')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AssignedLastMonth))
        ));

        let result = modal.handle_key(key(KeyCode::Char('2')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::AverageAssigned))
        ));

        let result = modal.handle_key(key(KeyCode::Char('3')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::Needed))
        ));

        let result = modal.handle_key(key(KeyCode::Char('4')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::ApplyBulkBudget(BulkBudgetOption::Net))
        ));
    }

    #[test]
    fn test_up_down_navigation() {
        let mut modal = new();

        modal.handle_key(key(KeyCode::Down), &test_state());
        assert_eq!(modal.selected(), 1);

        modal.handle_key(key(KeyCode::Up), &test_state());
        assert_eq!(modal.selected(), 0);
    }

    #[test]
    fn test_out_of_range_number_ignored() {
        let mut modal = new();
        let result = modal.handle_key(key(KeyCode::Char('5')), &test_state());
        assert!(matches!(result, ModalResult::Continue));

        let result = modal.handle_key(key(KeyCode::Char('0')), &test_state());
        assert!(matches!(result, ModalResult::Continue));
    }
}
