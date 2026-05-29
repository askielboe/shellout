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
mod tests;
