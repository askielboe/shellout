use ratatui::style::Color;

use crate::action::Action;

use super::OptionPickerModal;

const OPTIONS: &[&str] = &[
    "Reassign to another category",
    "Unassign from all transactions",
];

pub type CategoryDeletePickerModal = OptionPickerModal<Box<dyn Fn(usize) -> Action>>;

pub fn new(category: String) -> CategoryDeletePickerModal {
    let cat1 = category.clone();
    let cat2 = category.clone();
    OptionPickerModal::new(
        OPTIONS,
        format!(" Delete \"{}\" ", category),
        Color::Red,
        40,
        6,
        " j/k: select | 1-2: quick select | Enter: confirm | Esc: cancel",
        Box::new(move |i| match i {
            0 => Action::OpenCategoryPickerForReassign(cat1.clone()),
            _ => Action::DeleteCategoryUnassign(cat2.clone()),
        }),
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
        let modal = new("Test".to_string());
        assert_eq!(modal.selected(), 0);
    }

    #[test]
    fn test_escape_closes() {
        let mut modal = new("Test".to_string());
        let result = modal.handle_key(key(KeyCode::Esc), &test_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_j_moves_down() {
        let mut modal = new("Test".to_string());
        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert_eq!(modal.selected(), 1);
    }

    #[test]
    fn test_k_moves_up() {
        let mut modal = new("Test".to_string());
        modal.set_selected(1);
        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert_eq!(modal.selected(), 0);
    }

    #[test]
    fn test_k_at_top_stays_at_zero() {
        let mut modal = new("Test".to_string());
        modal.handle_key(key(KeyCode::Char('k')), &test_state());
        assert_eq!(modal.selected(), 0);
    }

    #[test]
    fn test_j_at_bottom_stays_at_last() {
        let mut modal = new("Test".to_string());
        modal.set_selected(1);
        modal.handle_key(key(KeyCode::Char('j')), &test_state());
        assert_eq!(modal.selected(), 1);
    }

    #[test]
    fn test_enter_returns_reassign_action_when_first_selected() {
        let mut modal = new("Groceries".to_string());
        modal.set_selected(0);
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::OpenCategoryPickerForReassign(cat)) if cat == "Groceries"
        ));
    }

    #[test]
    fn test_enter_returns_unassign_action_when_second_selected() {
        let mut modal = new("Groceries".to_string());
        modal.set_selected(1);
        let result = modal.handle_key(key(KeyCode::Enter), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::DeleteCategoryUnassign(cat)) if cat == "Groceries"
        ));
    }

    #[test]
    fn test_number_keys_quick_select() {
        let mut modal = new("Food".to_string());

        let result = modal.handle_key(key(KeyCode::Char('1')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::OpenCategoryPickerForReassign(cat)) if cat == "Food"
        ));

        let result = modal.handle_key(key(KeyCode::Char('2')), &test_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::DeleteCategoryUnassign(cat)) if cat == "Food"
        ));
    }
}
