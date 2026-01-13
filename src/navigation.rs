use ratatui::widgets::{ScrollbarState, TableState};

pub struct TableNavigator {
    pub table_state: TableState,
    pub scroll_state: ScrollbarState,
    len: usize,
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
    }

    pub fn page_down(&mut self, page_size: usize) {
        if self.len == 0 {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => (i + page_size).min(self.len - 1),
            None => 0,
        };
        self.select(Some(i));
    }

    pub fn page_up(&mut self, page_size: usize) {
        if self.len == 0 {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(page_size),
            None => 0,
        };
        self.select(Some(i));
    }

    pub fn home(&mut self) {
        if self.len > 0 {
            self.select(Some(0));
        }
    }

    pub fn end(&mut self) {
        if self.len > 0 {
            self.select(Some(self.len - 1));
        }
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
}
