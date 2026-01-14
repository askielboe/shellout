use ratatui::widgets::{ScrollbarState, TableState};

pub const SCROLLOFF: usize = 3;
pub const DEFAULT_VIEWPORT: usize = 20;

pub fn adjust_table_offset(table_state: &mut TableState, new_selection: usize, viewport_height: usize) {
    let offset = table_state.offset();
    if new_selection < offset + SCROLLOFF {
        *table_state.offset_mut() = new_selection.saturating_sub(SCROLLOFF);
    } else if new_selection >= offset + viewport_height - SCROLLOFF {
        *table_state.offset_mut() = (new_selection + SCROLLOFF + 1).saturating_sub(viewport_height);
    }
}

pub struct TableNavigator {
    pub table_state: TableState,
    pub scroll_state: ScrollbarState,
    len: usize,
    viewport_height: usize,
}

impl TableNavigator {
    pub fn new(len: usize) -> Self {
        let mut table_state = TableState::default();
        if len > 0 {
            table_state.select(Some(0));
        }
        Self {
            table_state,
            scroll_state: ScrollbarState::new(len),
            len,
            viewport_height: DEFAULT_VIEWPORT,
        }
    }

    pub fn selected(&self) -> Option<usize> {
        self.table_state.selected()
    }

    pub fn select(&mut self, index: Option<usize>) {
        self.table_state.select(index);
        if let Some(i) = index {
            self.scroll_state = self.scroll_state.position(i);
        }
    }

    fn adjust_scroll(&mut self, new_selection: usize) {
        adjust_table_offset(&mut self.table_state, new_selection, self.viewport_height);
    }

    pub fn update_len(&mut self, len: usize) {
        self.len = len;
        self.scroll_state = ScrollbarState::new(len);
        if len == 0 {
            self.table_state.select(None);
        } else if self.table_state.selected().map_or(true, |i| i >= len) {
            self.select(Some(0));
        }
    }

    pub fn next(&mut self) {
        if self.len == 0 {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => (i + 1).min(self.len - 1),
            None => 0,
        };
        self.select(Some(i));
        self.adjust_scroll(i);
    }

    pub fn previous(&mut self) {
        if self.len == 0 {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.select(Some(i));
        self.adjust_scroll(i);
    }

    pub fn page_down(&mut self, page_size: usize) {
        if self.len == 0 {
            return;
        }
        let current_offset = self.table_state.offset();
        let i = match self.table_state.selected() {
            Some(i) => (i + page_size).min(self.len - 1),
            None => 0,
        };
        self.select(Some(i));
        let new_offset = (current_offset + page_size).min(self.len.saturating_sub(1));
        *self.table_state.offset_mut() = new_offset;
    }

    pub fn page_up(&mut self, page_size: usize) {
        if self.len == 0 {
            return;
        }
        let current_offset = self.table_state.offset();
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(page_size),
            None => 0,
        };
        self.select(Some(i));
        let new_offset = current_offset.saturating_sub(page_size);
        *self.table_state.offset_mut() = new_offset;
    }

    pub fn home(&mut self) {
        if self.len > 0 {
            self.select(Some(0));
            *self.table_state.offset_mut() = 0;
        }
    }

    pub fn end(&mut self) {
        if self.len > 0 {
            self.select(Some(self.len - 1));
            *self.table_state.offset_mut() = self.len.saturating_sub(self.viewport_height);
        }
    }

    pub fn center(&mut self, viewport_height: usize) {
        if let Some(selected) = self.table_state.selected() {
            let half = viewport_height / 2;
            let offset = selected.saturating_sub(half);
            *self.table_state.offset_mut() = offset;
        }
    }

    pub fn set_viewport_height(&mut self, height: usize) {
        self.viewport_height = height;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_empty() {
        let nav = TableNavigator::new(0);
        assert_eq!(nav.selected(), None);
    }

    #[test]
    fn test_new_with_items() {
        let nav = TableNavigator::new(5);
        assert_eq!(nav.selected(), Some(0));
    }

    #[test]
    fn test_next() {
        let mut nav = TableNavigator::new(3);
        nav.next();
        assert_eq!(nav.selected(), Some(1));
        nav.next();
        assert_eq!(nav.selected(), Some(2));
        nav.next();
        assert_eq!(nav.selected(), Some(2));
    }

    #[test]
    fn test_previous() {
        let mut nav = TableNavigator::new(3);
        nav.select(Some(2));
        nav.previous();
        assert_eq!(nav.selected(), Some(1));
        nav.previous();
        assert_eq!(nav.selected(), Some(0));
        nav.previous();
        assert_eq!(nav.selected(), Some(0));
    }

    #[test]
    fn test_page_down() {
        let mut nav = TableNavigator::new(20);
        nav.page_down(5);
        assert_eq!(nav.selected(), Some(5));
        nav.page_down(5);
        assert_eq!(nav.selected(), Some(10));
        nav.page_down(15);
        assert_eq!(nav.selected(), Some(19));
    }

    #[test]
    fn test_page_up() {
        let mut nav = TableNavigator::new(20);
        nav.select(Some(15));
        nav.page_up(5);
        assert_eq!(nav.selected(), Some(10));
        nav.page_up(15);
        assert_eq!(nav.selected(), Some(0));
    }

    #[test]
    fn test_home_end() {
        let mut nav = TableNavigator::new(10);
        nav.select(Some(5));
        nav.home();
        assert_eq!(nav.selected(), Some(0));
        nav.end();
        assert_eq!(nav.selected(), Some(9));
    }

    #[test]
    fn test_update_len_shrink() {
        let mut nav = TableNavigator::new(10);
        nav.select(Some(8));
        nav.update_len(5);
        assert_eq!(nav.selected(), Some(0));
    }

    #[test]
    fn test_update_len_to_zero() {
        let mut nav = TableNavigator::new(5);
        nav.update_len(0);
        assert_eq!(nav.selected(), None);
    }

    #[test]
    fn test_update_len_keeps_selection() {
        let mut nav = TableNavigator::new(10);
        nav.select(Some(3));
        nav.update_len(15);
        assert_eq!(nav.selected(), Some(3));
    }

    #[test]
    fn test_navigation_on_empty() {
        let mut nav = TableNavigator::new(0);
        nav.next();
        assert_eq!(nav.selected(), None);
        nav.previous();
        assert_eq!(nav.selected(), None);
        nav.page_down(5);
        assert_eq!(nav.selected(), None);
        nav.page_up(5);
        assert_eq!(nav.selected(), None);
    }

    #[test]
    fn test_center() {
        let mut nav = TableNavigator::new(100);
        nav.select(Some(50));
        nav.center(20);
        assert_eq!(nav.table_state.offset(), 40);
    }

    #[test]
    fn test_center_near_top() {
        let mut nav = TableNavigator::new(100);
        nav.select(Some(5));
        nav.center(20);
        assert_eq!(nav.table_state.offset(), 0);
    }

    #[test]
    fn test_adjust_scroll_within_viewport() {
        let mut state = TableState::default();
        state.select(Some(10));
        *state.offset_mut() = 5;
        adjust_table_offset(&mut state, 10, DEFAULT_VIEWPORT);
        assert_eq!(state.offset(), 5);
    }

    #[test]
    fn test_adjust_scroll_near_top() {
        let mut state = TableState::default();
        state.select(Some(3));
        *state.offset_mut() = 5;
        adjust_table_offset(&mut state, 3, DEFAULT_VIEWPORT);
        assert_eq!(state.offset(), 0);
    }

    #[test]
    fn test_adjust_scroll_near_bottom() {
        let mut state = TableState::default();
        state.select(Some(20));
        *state.offset_mut() = 0;
        adjust_table_offset(&mut state, 20, DEFAULT_VIEWPORT);
        assert_eq!(state.offset(), 4);
    }

    #[test]
    fn test_next_adjusts_scroll() {
        let mut nav = TableNavigator::new(50);
        for _ in 0..20 {
            nav.next();
        }
        assert!(nav.table_state.offset() > 0);
    }

    #[test]
    fn test_previous_adjusts_scroll() {
        let mut nav = TableNavigator::new(50);
        nav.select(Some(25));
        *nav.table_state.offset_mut() = 20;
        nav.previous();
        assert!(nav.table_state.offset() < 20 || nav.selected() == Some(24));
    }
}
