use ratatui::widgets::{ScrollbarState, TableState};

use crate::models::ScheduledTransaction;

pub struct ScheduleView {
    pub schedules: Vec<ScheduledTransaction>,
    pub table_state: TableState,
    pub scroll_state: ScrollbarState,
}

impl ScheduleView {
    pub fn new(schedules: Vec<ScheduledTransaction>) -> Self {
        let len = schedules.len();
        let mut table_state = TableState::default();
        if !schedules.is_empty() {
            table_state.select(Some(0));
        }

        Self {
            schedules,
            table_state,
            scroll_state: ScrollbarState::new(len),
        }
    }

    pub fn next(&mut self) {
        if self.schedules.is_empty() {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => (i + 1).min(self.schedules.len() - 1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    pub fn previous(&mut self) {
        if self.schedules.is_empty() {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    pub fn selected(&self) -> Option<&ScheduledTransaction> {
        self.table_state.selected().and_then(|i| self.schedules.get(i))
    }

    pub fn delete_selected(&mut self) -> Option<String> {
        let selected = self.table_state.selected()?;
        if selected >= self.schedules.len() {
            return None;
        }

        let removed = self.schedules.remove(selected);
        let len = self.schedules.len();
        self.scroll_state = ScrollbarState::new(len);

        if self.schedules.is_empty() {
            self.table_state.select(None);
        } else {
            let new_selection = selected.min(len - 1);
            self.table_state.select(Some(new_selection));
            self.scroll_state = self.scroll_state.position(new_selection);
        }

        Some(removed.id)
    }

    pub fn refresh(&mut self, schedules: Vec<ScheduledTransaction>) {
        let selected = self.table_state.selected().unwrap_or(0);
        self.schedules = schedules;
        let len = self.schedules.len();
        self.scroll_state = ScrollbarState::new(len);

        if self.schedules.is_empty() {
            self.table_state.select(None);
        } else {
            let new_selection = selected.min(len - 1);
            self.table_state.select(Some(new_selection));
            self.scroll_state = self.scroll_state.position(new_selection);
        }
    }

    pub fn add(&mut self, schedule: ScheduledTransaction) {
        let insert_pos = self.schedules.iter()
            .position(|s| s.next_date > schedule.next_date)
            .unwrap_or(self.schedules.len());

        self.schedules.insert(insert_pos, schedule);
        let len = self.schedules.len();
        self.scroll_state = ScrollbarState::new(len);
        self.table_state.select(Some(insert_pos));
        self.scroll_state = self.scroll_state.position(insert_pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Recurrence;
    use rust_decimal::Decimal;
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

    #[test]
    fn test_schedule_view_initialization() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-15", dec!(-100)),
            create_test_schedule("2", "2025-02-15", dec!(-200)),
        ];

        let view = ScheduleView::new(schedules);

        assert_eq!(view.schedules.len(), 2);
        assert_eq!(view.table_state.selected(), Some(0));
    }

    #[test]
    fn test_schedule_view_empty() {
        let view = ScheduleView::new(vec![]);

        assert_eq!(view.schedules.len(), 0);
        assert_eq!(view.table_state.selected(), None);
    }

    #[test]
    fn test_schedule_view_navigation() {
        let schedules = vec![
            create_test_schedule("1", "2025-01-15", dec!(-100)),
            create_test_schedule("2", "2025-02-15", dec!(-200)),
            create_test_schedule("3", "2025-03-15", dec!(-300)),
        ];

        let mut view = ScheduleView::new(schedules);

        assert_eq!(view.table_state.selected(), Some(0));

        view.next();
        assert_eq!(view.table_state.selected(), Some(1));

        view.next();
        assert_eq!(view.table_state.selected(), Some(2));

        view.next();
        assert_eq!(view.table_state.selected(), Some(2));

        view.previous();
        assert_eq!(view.table_state.selected(), Some(1));

        view.previous();
        assert_eq!(view.table_state.selected(), Some(0));

        view.previous();
        assert_eq!(view.table_state.selected(), Some(0));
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
        assert_eq!(view.table_state.selected(), Some(1));

        let deleted_id = view.delete_selected();
        assert_eq!(deleted_id, Some("2".to_string()));
        assert_eq!(view.schedules.len(), 2);
        assert_eq!(view.table_state.selected(), Some(1));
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
        assert_eq!(view.table_state.selected(), Some(1));

        let deleted_id = view.delete_selected();
        assert_eq!(deleted_id, Some("2".to_string()));
        assert_eq!(view.schedules.len(), 1);
        assert_eq!(view.table_state.selected(), Some(0));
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
        assert_eq!(view.table_state.selected(), Some(1));
    }
}
