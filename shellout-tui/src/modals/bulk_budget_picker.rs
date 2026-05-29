use ratatui::style::Color;

use crate::action::{Action, BulkBudgetOption};

use super::OptionPickerModal;

const OPTIONS: &[&str] = &["Assigned Last Month", "Average Assigned", "Needed", "Net"];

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
mod tests;
