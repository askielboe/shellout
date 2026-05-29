use crate::app::{Focus, ViewMode};
use crate::components::schedule::ScheduleSection;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct NavigationSnapshot {
    pub view_mode: ViewMode,
    pub focus: Focus,
    pub category_panel_open: bool,

    pub selected_account: Option<String>,

    pub transaction_selected: Option<usize>,
    pub transaction_offset: usize,

    pub budget_month: Option<String>,
    pub budget_category_idx: Option<usize>,
    pub budget_category_offset: usize,
    pub budget_detail_selected: Option<usize>,
    pub budget_detail_scroll: usize,

    pub schedule_section: ScheduleSection,
    pub schedule_selected: Option<usize>,
    pub schedule_offset: usize,
    pub schedule_suggestions_selected: Option<usize>,
    pub schedule_suggestions_offset: usize,
}

/// Vim-like jumplist for navigating back/forward through views.
pub struct NavigationHistory {
    back_stack: Vec<NavigationSnapshot>,
    forward_stack: Vec<NavigationSnapshot>,
    capacity: usize,
}

impl NavigationHistory {
    pub fn new(capacity: usize) -> Self {
        Self {
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            capacity,
        }
    }

    pub fn push(&mut self, current: NavigationSnapshot) {
        if self.back_stack.last() == Some(&current) {
            return;
        }

        self.forward_stack.clear();
        self.back_stack.push(current);

        if self.back_stack.len() > self.capacity {
            self.back_stack.remove(0);
        }
    }

    pub fn back(&mut self, current: NavigationSnapshot) -> Option<NavigationSnapshot> {
        let previous = self.back_stack.pop()?;
        self.forward_stack.push(current);
        Some(previous)
    }

    pub fn forward(&mut self, current: NavigationSnapshot) -> Option<NavigationSnapshot> {
        let next = self.forward_stack.pop()?;
        self.back_stack.push(current);
        Some(next)
    }
}

#[cfg(test)]
mod tests;
