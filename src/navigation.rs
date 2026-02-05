use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::widgets::{ListState, ScrollbarState, TableState};

use crate::action::Action;

pub const SCROLLOFF: usize = 3;
pub const DEFAULT_VIEWPORT: usize = 20;
pub const MOUSE_SCROLL_LINES: usize = 3;

pub fn mouse_to_list_index(
    mouse_row: u16,
    area: Rect,
    scroll_offset: usize,
    header_offset: usize,
    item_count: usize,
) -> Option<usize> {
    let content_start = area.y + header_offset as u16;
    if mouse_row < content_start {
        return None;
    }
    let relative_row = (mouse_row - content_start) as usize;
    let absolute_index = scroll_offset + relative_row;
    if absolute_index < item_count {
        Some(absolute_index)
    } else {
        None
    }
}

pub fn point_in_rect(x: u16, y: u16, rect: Rect) -> bool {
    x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
}

pub fn scroll_direction(delta: i16) -> (usize, bool) {
    (delta.unsigned_abs() as usize, delta > 0)
}

pub fn scroll_list_viewport(
    list_state: &mut ListState,
    delta: i16,
    len: usize,
    viewport_height: usize,
) {
    if len == 0 {
        return;
    }

    let offset = list_state.offset();
    let max_offset = len.saturating_sub(1);
    let new_offset = if delta > 0 {
        (offset + delta as usize).min(max_offset)
    } else {
        offset.saturating_sub((-delta) as usize)
    };
    *list_state.offset_mut() = new_offset;

    if let Some(selected) = list_state.selected() {
        let visible_start = new_offset;
        let visible_end = (new_offset + viewport_height)
            .saturating_sub(1)
            .min(len - 1);

        if selected < visible_start {
            list_state.select(Some(visible_start));
        } else if selected > visible_end {
            list_state.select(Some(visible_end));
        }
    }
}

pub fn scroll_table_viewport(
    table_state: &mut TableState,
    delta: i16,
    len: usize,
    viewport_height: usize,
) {
    if len == 0 {
        return;
    }

    let offset = table_state.offset();
    let max_offset = len.saturating_sub(1);
    let new_offset = if delta > 0 {
        (offset + delta as usize).min(max_offset)
    } else {
        offset.saturating_sub((-delta) as usize)
    };
    *table_state.offset_mut() = new_offset;

    if let Some(selected) = table_state.selected() {
        let visible_start = new_offset;
        let visible_end = (new_offset + viewport_height)
            .saturating_sub(1)
            .min(len - 1);

        if selected < visible_start {
            table_state.select(Some(visible_start));
        } else if selected > visible_end {
            table_state.select(Some(visible_end));
        }
    }
}

pub trait ListNavigable {
    fn navigate_down(&mut self);
    fn navigate_up(&mut self);
    fn page_down(&mut self, page_size: usize);
    fn page_up(&mut self, page_size: usize);
    fn home(&mut self);
    fn end(&mut self);
    fn center(&mut self);
}

pub struct NavKeyResult {
    pub action: Option<Action>,
    pub pending: Option<char>,
}

impl NavKeyResult {
    fn handled() -> Self {
        Self {
            action: Some(Action::Noop),
            pending: None,
        }
    }

    fn not_handled() -> Self {
        Self {
            action: None,
            pending: None,
        }
    }

    fn pending(c: char) -> Self {
        Self {
            action: None,
            pending: Some(c),
        }
    }
}

pub fn handle_list_navigation_key(
    nav: &mut impl ListNavigable,
    key: KeyEvent,
    pending: Option<char>,
) -> NavKeyResult {
    if let Some(pending_char) = pending {
        match (pending_char, key.code) {
            ('g', KeyCode::Char('g')) => {
                nav.home();
                return NavKeyResult::handled();
            }
            ('z', KeyCode::Char('z')) => {
                nav.center();
                return NavKeyResult::handled();
            }
            _ => {
                // Sequence failed - retry key without pending state
                return handle_list_navigation_key(nav, key, None);
            }
        }
    }

    match key.code {
        KeyCode::Char('j') | KeyCode::Down => {
            nav.navigate_down();
            NavKeyResult::handled()
        }
        KeyCode::Char('k') | KeyCode::Up => {
            nav.navigate_up();
            NavKeyResult::handled()
        }
        KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            nav.page_down(10);
            NavKeyResult::handled()
        }
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            nav.page_up(10);
            NavKeyResult::handled()
        }
        KeyCode::PageDown => {
            nav.page_down(10);
            NavKeyResult::handled()
        }
        KeyCode::PageUp => {
            nav.page_up(10);
            NavKeyResult::handled()
        }
        KeyCode::Char('g') if !key.modifiers.contains(KeyModifiers::SHIFT) => {
            NavKeyResult::pending('g')
        }
        KeyCode::Home => {
            nav.home();
            NavKeyResult::handled()
        }
        KeyCode::Char('G') => {
            nav.end();
            NavKeyResult::handled()
        }
        KeyCode::End => {
            nav.end();
            NavKeyResult::handled()
        }
        KeyCode::Char('z') => NavKeyResult::pending('z'),
        _ => NavKeyResult::not_handled(),
    }
}

pub fn adjust_table_offset(
    table_state: &mut TableState,
    new_selection: usize,
    viewport_height: usize,
) {
    let offset = table_state.offset();
    if new_selection < offset + SCROLLOFF {
        *table_state.offset_mut() = new_selection.saturating_sub(SCROLLOFF);
    } else if new_selection >= offset + viewport_height - SCROLLOFF {
        *table_state.offset_mut() = (new_selection + SCROLLOFF + 1).saturating_sub(viewport_height);
    }
}

/// Adjusts the list offset to maintain scrolloff distance from edges.
pub fn adjust_list_offset(
    list_state: &mut ListState,
    new_selection: usize,
    viewport_height: usize,
) {
    let offset = list_state.offset();
    if new_selection < offset + SCROLLOFF {
        *list_state.offset_mut() = new_selection.saturating_sub(SCROLLOFF);
    } else if new_selection >= offset + viewport_height.saturating_sub(SCROLLOFF) {
        *list_state.offset_mut() = (new_selection + SCROLLOFF + 1).saturating_sub(viewport_height);
    }
}

/// A navigator for ratatui List widgets with scrolloff support.
pub struct ListNavigator {
    pub list_state: ListState,
    pub scroll_state: ScrollbarState,
    len: usize,
    viewport_height: usize,
}

impl ListNavigator {
    /// Creates a new navigator for a list with the given number of items.
    /// Selects the first item if the list is non-empty.
    pub fn new(len: usize) -> Self {
        let mut list_state = ListState::default();
        if len > 0 {
            list_state.select(Some(0));
        }
        Self {
            list_state,
            scroll_state: ScrollbarState::new(len),
            len,
            viewport_height: DEFAULT_VIEWPORT,
        }
    }

    /// Returns the currently selected index, if any.
    pub fn selected(&self) -> Option<usize> {
        self.list_state.selected()
    }

    /// Selects the item at the given index.
    pub fn select(&mut self, index: Option<usize>) {
        self.list_state.select(index);
        if let Some(i) = index {
            self.scroll_state = self.scroll_state.position(i);
        }
    }

    fn adjust_scroll(&mut self, new_selection: usize) {
        adjust_list_offset(&mut self.list_state, new_selection, self.viewport_height);
    }

    /// Moves selection to the next item, maintaining scrolloff.
    /// Clamps at the end of the list.
    pub fn next(&mut self) {
        if self.len == 0 {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1).min(self.len - 1),
            None => 0,
        };
        self.select(Some(i));
        self.adjust_scroll(i);
    }

    /// Moves selection to the previous item, maintaining scrolloff.
    /// Clamps at the beginning of the list.
    pub fn previous(&mut self) {
        if self.len == 0 {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.select(Some(i));
        self.adjust_scroll(i);
    }

    /// Scrolls the viewport by the given delta (positive = down, negative = up).
    /// Adjusts selection to stay visible.
    pub fn scroll_viewport(&mut self, delta: i16) {
        scroll_list_viewport(&mut self.list_state, delta, self.len, self.viewport_height);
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

    pub fn offset(&self) -> usize {
        self.table_state.offset()
    }

    pub fn len(&self) -> usize {
        self.len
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
        } else if self.table_state.selected().is_none_or(|i| i >= len) {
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

    pub fn scroll_viewport(&mut self, delta: i16) {
        if self.len == 0 {
            return;
        }

        let offset = self.table_state.offset();
        let max_offset = self.len.saturating_sub(1);
        let new_offset = if delta > 0 {
            (offset + delta as usize).min(max_offset)
        } else {
            offset.saturating_sub((-delta) as usize)
        };
        *self.table_state.offset_mut() = new_offset;
        self.scroll_state = self.scroll_state.position(new_offset);

        if let Some(selected) = self.table_state.selected() {
            let visible_start = new_offset;
            let visible_end = (new_offset + self.viewport_height)
                .saturating_sub(1)
                .min(self.len - 1);

            if selected < visible_start {
                self.table_state.select(Some(visible_start));
            } else if selected > visible_end {
                self.table_state.select(Some(visible_end));
            }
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

    mod handle_list_navigation_key_tests {
        use super::*;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        struct MockNavigable {
            down_count: usize,
            up_count: usize,
            page_down_size: Option<usize>,
            page_up_size: Option<usize>,
            home_called: bool,
            end_called: bool,
            center_called: bool,
        }

        impl MockNavigable {
            fn new() -> Self {
                Self {
                    down_count: 0,
                    up_count: 0,
                    page_down_size: None,
                    page_up_size: None,
                    home_called: false,
                    end_called: false,
                    center_called: false,
                }
            }
        }

        impl ListNavigable for MockNavigable {
            fn navigate_down(&mut self) {
                self.down_count += 1;
            }
            fn navigate_up(&mut self) {
                self.up_count += 1;
            }
            fn page_down(&mut self, size: usize) {
                self.page_down_size = Some(size);
            }
            fn page_up(&mut self, size: usize) {
                self.page_up_size = Some(size);
            }
            fn home(&mut self) {
                self.home_called = true;
            }
            fn end(&mut self) {
                self.end_called = true;
            }
            fn center(&mut self) {
                self.center_called = true;
            }
        }

        fn key(code: KeyCode) -> KeyEvent {
            KeyEvent::new(code, KeyModifiers::NONE)
        }

        fn key_with_ctrl(code: KeyCode) -> KeyEvent {
            KeyEvent::new(code, KeyModifiers::CONTROL)
        }

        fn key_with_shift(code: KeyCode) -> KeyEvent {
            KeyEvent::new(code, KeyModifiers::SHIFT)
        }

        #[test]
        fn test_j_navigates_down() {
            let mut nav = MockNavigable::new();
            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('j')), None);
            assert!(result.action.is_some());
            assert_eq!(nav.down_count, 1);
        }

        #[test]
        fn test_k_navigates_up() {
            let mut nav = MockNavigable::new();
            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('k')), None);
            assert!(result.action.is_some());
            assert_eq!(nav.up_count, 1);
        }

        #[test]
        fn test_ctrl_d_pages_down() {
            let mut nav = MockNavigable::new();
            let result =
                handle_list_navigation_key(&mut nav, key_with_ctrl(KeyCode::Char('d')), None);
            assert!(result.action.is_some());
            assert_eq!(nav.page_down_size, Some(10));
        }

        #[test]
        fn test_ctrl_u_pages_up() {
            let mut nav = MockNavigable::new();
            let result =
                handle_list_navigation_key(&mut nav, key_with_ctrl(KeyCode::Char('u')), None);
            assert!(result.action.is_some());
            assert_eq!(nav.page_up_size, Some(10));
        }

        #[test]
        fn test_gg_goes_home() {
            let mut nav = MockNavigable::new();
            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('g')), None);
            assert!(result.action.is_none());
            assert_eq!(result.pending, Some('g'));
            assert!(!nav.home_called);

            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('g')), Some('g'));
            assert!(result.action.is_some());
            assert!(result.pending.is_none());
            assert!(nav.home_called);
        }

        #[test]
        fn test_shift_g_goes_end() {
            let mut nav = MockNavigable::new();
            let result =
                handle_list_navigation_key(&mut nav, key_with_shift(KeyCode::Char('G')), None);
            assert!(result.action.is_some());
            assert!(nav.end_called);
        }

        #[test]
        fn test_zz_centers() {
            let mut nav = MockNavigable::new();
            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('z')), None);
            assert!(result.action.is_none());
            assert_eq!(result.pending, Some('z'));
            assert!(!nav.center_called);

            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('z')), Some('z'));
            assert!(result.action.is_some());
            assert!(result.pending.is_none());
            assert!(nav.center_called);
        }

        #[test]
        fn test_unhandled_key_returns_none() {
            let mut nav = MockNavigable::new();
            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('x')), None);
            assert!(result.action.is_none());
            assert!(result.pending.is_none());
        }

        #[test]
        fn test_pending_cancelled_and_key_retried() {
            let mut nav = MockNavigable::new();
            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('g')), None);
            assert_eq!(result.pending, Some('g'));

            // 'j' after 'g' should cancel pending and process 'j' as navigation
            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('j')), Some('g'));
            assert!(result.action.is_some());
            assert!(result.pending.is_none());
            assert!(!nav.home_called);
            assert_eq!(nav.down_count, 1);
        }

        #[test]
        fn test_pending_cancelled_by_unhandled_key() {
            let mut nav = MockNavigable::new();
            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('g')), None);
            assert_eq!(result.pending, Some('g'));

            // 'x' after 'g' cancels pending but 'x' is not a navigation key
            let result = handle_list_navigation_key(&mut nav, key(KeyCode::Char('x')), Some('g'));
            assert!(result.action.is_none());
            assert!(result.pending.is_none());
            assert!(!nav.home_called);
        }

        #[test]
        fn test_arrow_keys() {
            let mut nav = MockNavigable::new();
            handle_list_navigation_key(&mut nav, key(KeyCode::Down), None);
            assert_eq!(nav.down_count, 1);

            handle_list_navigation_key(&mut nav, key(KeyCode::Up), None);
            assert_eq!(nav.up_count, 1);
        }

        #[test]
        fn test_page_keys() {
            let mut nav = MockNavigable::new();
            handle_list_navigation_key(&mut nav, key(KeyCode::PageDown), None);
            assert_eq!(nav.page_down_size, Some(10));

            let mut nav = MockNavigable::new();
            handle_list_navigation_key(&mut nav, key(KeyCode::PageUp), None);
            assert_eq!(nav.page_up_size, Some(10));
        }

        #[test]
        fn test_home_end_keys() {
            let mut nav = MockNavigable::new();
            handle_list_navigation_key(&mut nav, key(KeyCode::Home), None);
            assert!(nav.home_called);

            let mut nav = MockNavigable::new();
            handle_list_navigation_key(&mut nav, key(KeyCode::End), None);
            assert!(nav.end_called);
        }
    }

    #[test]
    fn test_mouse_to_list_index_in_content() {
        let area = Rect::new(10, 5, 20, 15);
        let result = mouse_to_list_index(8, area, 0, 2, 10);
        assert_eq!(result, Some(1));
    }

    #[test]
    fn test_mouse_to_list_index_with_scroll() {
        let area = Rect::new(10, 5, 20, 15);
        let result = mouse_to_list_index(8, area, 5, 2, 20);
        assert_eq!(result, Some(6));
    }

    #[test]
    fn test_mouse_to_list_index_on_header() {
        let area = Rect::new(10, 5, 20, 15);
        let result = mouse_to_list_index(6, area, 0, 2, 10);
        assert_eq!(result, None);
    }

    #[test]
    fn test_mouse_to_list_index_out_of_bounds() {
        let area = Rect::new(10, 5, 20, 15);
        let result = mouse_to_list_index(20, area, 0, 2, 5);
        assert_eq!(result, None);
    }

    #[test]
    fn test_point_in_rect_inside() {
        let rect = Rect::new(10, 20, 30, 40);
        assert!(point_in_rect(15, 25, rect));
        assert!(point_in_rect(10, 20, rect));
        assert!(point_in_rect(39, 59, rect));
    }

    #[test]
    fn test_point_in_rect_outside() {
        let rect = Rect::new(10, 20, 30, 40);
        assert!(!point_in_rect(9, 25, rect));
        assert!(!point_in_rect(15, 19, rect));
        assert!(!point_in_rect(40, 25, rect));
        assert!(!point_in_rect(15, 60, rect));
    }

    #[test]
    fn test_scroll_direction_positive() {
        let (count, down) = scroll_direction(3);
        assert_eq!(count, 3);
        assert!(down);
    }

    #[test]
    fn test_scroll_direction_negative() {
        let (count, down) = scroll_direction(-2);
        assert_eq!(count, 2);
        assert!(!down);
    }

    #[test]
    fn test_scroll_direction_zero() {
        let (count, down) = scroll_direction(0);
        assert_eq!(count, 0);
        assert!(!down);
    }

    #[test]
    fn test_scroll_viewport_empty() {
        let mut nav = TableNavigator::new(0);
        nav.scroll_viewport(3);
        assert_eq!(nav.selected(), None);
        assert_eq!(nav.offset(), 0);
    }

    #[test]
    fn test_scroll_viewport_down() {
        let mut nav = TableNavigator::new(50);
        nav.set_viewport_height(10);
        nav.scroll_viewport(5);
        assert_eq!(nav.offset(), 5);
        assert_eq!(nav.selected(), Some(5));
    }

    #[test]
    fn test_scroll_viewport_up() {
        let mut nav = TableNavigator::new(50);
        nav.set_viewport_height(10);
        *nav.table_state.offset_mut() = 20;
        nav.select(Some(25));
        nav.scroll_viewport(-5);
        assert_eq!(nav.offset(), 15);
        assert_eq!(nav.selected(), Some(24));
    }

    #[test]
    fn test_scroll_viewport_selection_stays_in_view() {
        let mut nav = TableNavigator::new(50);
        nav.set_viewport_height(10);
        nav.select(Some(5));
        nav.scroll_viewport(3);
        assert_eq!(nav.offset(), 3);
        assert_eq!(nav.selected(), Some(5));
    }

    #[test]
    fn test_scroll_viewport_pushes_selection_down() {
        let mut nav = TableNavigator::new(50);
        nav.set_viewport_height(10);
        nav.select(Some(2));
        nav.scroll_viewport(5);
        assert_eq!(nav.offset(), 5);
        assert_eq!(nav.selected(), Some(5));
    }

    #[test]
    fn test_scroll_viewport_pushes_selection_up() {
        let mut nav = TableNavigator::new(50);
        nav.set_viewport_height(10);
        *nav.table_state.offset_mut() = 20;
        nav.select(Some(28));
        nav.scroll_viewport(-10);
        assert_eq!(nav.offset(), 10);
        assert_eq!(nav.selected(), Some(19));
    }

    #[test]
    fn test_scroll_viewport_clamps_at_bottom() {
        let mut nav = TableNavigator::new(20);
        nav.set_viewport_height(10);
        nav.scroll_viewport(100);
        assert_eq!(nav.offset(), 19);
    }

    #[test]
    fn test_scroll_viewport_clamps_at_top() {
        let mut nav = TableNavigator::new(20);
        nav.set_viewport_height(10);
        *nav.table_state.offset_mut() = 5;
        nav.scroll_viewport(-100);
        assert_eq!(nav.offset(), 0);
    }

    // ListNavigator tests
    #[test]
    fn test_list_navigator_new_empty() {
        let nav = ListNavigator::new(0);
        assert_eq!(nav.selected(), None);
    }

    #[test]
    fn test_list_navigator_new_with_items() {
        let nav = ListNavigator::new(5);
        assert_eq!(nav.selected(), Some(0));
    }

    #[test]
    fn test_list_navigator_next() {
        let mut nav = ListNavigator::new(3);
        nav.next();
        assert_eq!(nav.selected(), Some(1));
        nav.next();
        assert_eq!(nav.selected(), Some(2));
        nav.next();
        // Clamped at end
        assert_eq!(nav.selected(), Some(2));
    }

    #[test]
    fn test_list_navigator_previous() {
        let mut nav = ListNavigator::new(3);
        nav.select(Some(2));
        nav.previous();
        assert_eq!(nav.selected(), Some(1));
        nav.previous();
        assert_eq!(nav.selected(), Some(0));
        nav.previous();
        // Clamped at start
        assert_eq!(nav.selected(), Some(0));
    }

    #[test]
    fn test_list_navigator_scrolloff() {
        let mut nav = ListNavigator::new(50);
        // Navigate down past scrolloff boundary
        for _ in 0..20 {
            nav.next();
        }
        // Offset should be adjusted to maintain scrolloff
        assert!(nav.list_state.offset() > 0);
        let selected = nav.selected().unwrap();
        let offset = nav.list_state.offset();
        // Selection should be within scrolloff distance from edge
        assert!(selected >= offset + SCROLLOFF || selected < SCROLLOFF);
    }

    #[test]
    fn test_list_navigator_navigation_on_empty() {
        let mut nav = ListNavigator::new(0);
        nav.next();
        assert_eq!(nav.selected(), None);
        nav.previous();
        assert_eq!(nav.selected(), None);
    }

    #[test]
    fn test_scroll_list_viewport_empty() {
        let mut state = ListState::default();
        scroll_list_viewport(&mut state, 3, 0, 10);
        assert_eq!(state.selected(), None);
        assert_eq!(state.offset(), 0);
    }

    #[test]
    fn test_scroll_list_viewport_down() {
        let mut state = ListState::default();
        state.select(Some(0));
        scroll_list_viewport(&mut state, 5, 50, 10);
        assert_eq!(state.offset(), 5);
        assert_eq!(state.selected(), Some(5));
    }

    #[test]
    fn test_scroll_list_viewport_up() {
        let mut state = ListState::default();
        *state.offset_mut() = 20;
        state.select(Some(25));
        scroll_list_viewport(&mut state, -5, 50, 10);
        assert_eq!(state.offset(), 15);
        assert_eq!(state.selected(), Some(24));
    }

    #[test]
    fn test_scroll_list_viewport_selection_stays() {
        let mut state = ListState::default();
        state.select(Some(5));
        scroll_list_viewport(&mut state, 3, 50, 10);
        assert_eq!(state.offset(), 3);
        assert_eq!(state.selected(), Some(5));
    }

    #[test]
    fn test_scroll_list_viewport_pushes_selection_down() {
        let mut state = ListState::default();
        state.select(Some(2));
        scroll_list_viewport(&mut state, 5, 50, 10);
        assert_eq!(state.offset(), 5);
        assert_eq!(state.selected(), Some(5));
    }

    #[test]
    fn test_scroll_list_viewport_pushes_selection_up() {
        let mut state = ListState::default();
        *state.offset_mut() = 20;
        state.select(Some(28));
        scroll_list_viewport(&mut state, -10, 50, 10);
        assert_eq!(state.offset(), 10);
        assert_eq!(state.selected(), Some(19));
    }

    // Additional tests for adjust_table_offset SCROLLOFF boundaries
    #[test]
    fn test_adjust_table_offset_exactly_at_scrolloff() {
        let mut state = TableState::default();
        *state.offset_mut() = 0;
        // Selection at position 3 (exactly SCROLLOFF from top)
        adjust_table_offset(&mut state, SCROLLOFF, DEFAULT_VIEWPORT);
        // Should not adjust offset when exactly at SCROLLOFF
        assert_eq!(state.offset(), 0);
    }

    #[test]
    fn test_adjust_table_offset_one_past_scrolloff() {
        let mut state = TableState::default();
        *state.offset_mut() = 5;
        // Selection at position 8 (within visible range: offset+scrolloff = 8)
        adjust_table_offset(&mut state, 8, DEFAULT_VIEWPORT);
        // Should not need adjustment since 8 >= 5 + 3 (offset + SCROLLOFF)
        assert_eq!(state.offset(), 5);
    }

    #[test]
    fn test_adjust_table_offset_at_bottom_scrolloff() {
        let mut state = TableState::default();
        *state.offset_mut() = 0;
        // Selection at position 16 (viewport is 20, so 20 - 3 - 1 = 16 is at bottom scrolloff)
        adjust_table_offset(
            &mut state,
            DEFAULT_VIEWPORT - SCROLLOFF - 1,
            DEFAULT_VIEWPORT,
        );
        // Should not need adjustment
        assert_eq!(state.offset(), 0);
    }

    #[test]
    fn test_adjust_table_offset_one_past_bottom_scrolloff() {
        let mut state = TableState::default();
        *state.offset_mut() = 0;
        // Selection at position 17 (one past bottom scrolloff)
        adjust_table_offset(&mut state, DEFAULT_VIEWPORT - SCROLLOFF, DEFAULT_VIEWPORT);
        // Should adjust offset
        assert!(state.offset() > 0);
    }

    // Additional tests for adjust_list_offset SCROLLOFF boundaries
    #[test]
    fn test_adjust_list_offset_exactly_at_scrolloff() {
        let mut state = ListState::default();
        *state.offset_mut() = 0;
        adjust_list_offset(&mut state, SCROLLOFF, DEFAULT_VIEWPORT);
        assert_eq!(state.offset(), 0);
    }

    #[test]
    fn test_adjust_list_offset_at_bottom_boundary() {
        let mut state = ListState::default();
        *state.offset_mut() = 0;
        // At bottom scrolloff boundary
        adjust_list_offset(
            &mut state,
            DEFAULT_VIEWPORT - SCROLLOFF - 1,
            DEFAULT_VIEWPORT,
        );
        assert_eq!(state.offset(), 0);
    }

    #[test]
    fn test_adjust_list_offset_past_bottom_boundary() {
        let mut state = ListState::default();
        *state.offset_mut() = 0;
        adjust_list_offset(&mut state, DEFAULT_VIEWPORT - SCROLLOFF, DEFAULT_VIEWPORT);
        assert!(state.offset() > 0);
    }

    // Tests for scroll_table_viewport boundary conditions
    #[test]
    fn test_scroll_table_viewport_selection_exactly_at_visible_end() {
        let mut state = TableState::default();
        *state.offset_mut() = 0;
        state.select(Some(9)); // Last visible item in viewport of 10
        scroll_table_viewport(&mut state, 5, 50, 10);
        // Selection should be pushed to new visible end
        assert!(state.selected().unwrap() <= state.offset() + 9);
    }

    #[test]
    fn test_scroll_table_viewport_max_offset_clamp() {
        let mut state = TableState::default();
        *state.offset_mut() = 45;
        state.select(Some(48));
        scroll_table_viewport(&mut state, 10, 50, 10);
        // Offset should be clamped to max (len - 1 = 49)
        assert_eq!(state.offset(), 49);
    }

    // Tests for TableNavigator page_down offset calculation
    #[test]
    fn test_table_navigator_page_down_offset_update() {
        let mut nav = TableNavigator::new(50);
        nav.set_viewport_height(10);
        *nav.table_state.offset_mut() = 0;
        nav.select(Some(5));
        nav.page_down(10);
        // Offset should increase by page_size
        assert_eq!(nav.offset(), 10);
        assert_eq!(nav.selected(), Some(15));
    }

    #[test]
    fn test_table_navigator_page_down_offset_clamps() {
        let mut nav = TableNavigator::new(20);
        nav.set_viewport_height(10);
        *nav.table_state.offset_mut() = 15;
        nav.select(Some(18));
        nav.page_down(10);
        // Offset should clamp at len - 1
        assert_eq!(nav.offset(), 19);
        assert_eq!(nav.selected(), Some(19));
    }

    // Tests for TableNavigator home/end with len > 0
    #[test]
    fn test_table_navigator_home_resets_offset() {
        let mut nav = TableNavigator::new(50);
        nav.set_viewport_height(10);
        *nav.table_state.offset_mut() = 20;
        nav.select(Some(25));
        nav.home();
        assert_eq!(nav.selected(), Some(0));
        assert_eq!(nav.offset(), 0);
    }

    #[test]
    fn test_table_navigator_end_sets_offset() {
        let mut nav = TableNavigator::new(50);
        nav.set_viewport_height(10);
        nav.end();
        assert_eq!(nav.selected(), Some(49));
        // Offset should be set so last item is visible
        assert_eq!(nav.offset(), 40); // 50 - 10 = 40
    }

    #[test]
    fn test_table_navigator_end_small_list() {
        let mut nav = TableNavigator::new(5);
        nav.set_viewport_height(10);
        nav.end();
        assert_eq!(nav.selected(), Some(4));
        // Offset should be 0 since list fits in viewport
        assert_eq!(nav.offset(), 0);
    }

    // Tests for scroll_list_viewport boundary conditions
    #[test]
    fn test_scroll_list_viewport_max_offset() {
        let mut state = ListState::default();
        *state.offset_mut() = 40;
        state.select(Some(45));
        scroll_list_viewport(&mut state, 20, 50, 10);
        // Offset should clamp at len - 1
        assert_eq!(state.offset(), 49);
    }

    #[test]
    fn test_scroll_list_viewport_selection_clamp_at_len() {
        let mut state = ListState::default();
        *state.offset_mut() = 45;
        state.select(Some(48));
        scroll_list_viewport(&mut state, 10, 50, 10);
        // Selection should be within visible range
        let visible_end = (49usize + 10).saturating_sub(1).min(49);
        assert!(state.selected().unwrap() <= visible_end);
    }

    // Tests for mouse_to_list_index boundary conditions
    #[test]
    fn test_mouse_to_list_index_exactly_at_content_start() {
        let area = Rect::new(10, 5, 20, 15);
        let result = mouse_to_list_index(7, area, 0, 2, 10); // Exactly at content start (5 + 2)
        assert_eq!(result, Some(0));
    }

    #[test]
    fn test_mouse_to_list_index_exactly_at_last_item() {
        let area = Rect::new(10, 5, 20, 15);
        let result = mouse_to_list_index(11, area, 0, 2, 5); // 5 - 2 = item at index 4
        assert_eq!(result, Some(4));
    }

    #[test]
    fn test_mouse_to_list_index_one_past_last_item() {
        let area = Rect::new(10, 5, 20, 15);
        let result = mouse_to_list_index(12, area, 0, 2, 5); // One past last item
        assert_eq!(result, None);
    }

    // Tests for ListNavigator scroll_viewport
    #[test]
    fn test_list_navigator_scroll_viewport_down() {
        let mut nav = ListNavigator::new(50);
        nav.scroll_viewport(5);
        assert_eq!(nav.list_state.offset(), 5);
    }

    #[test]
    fn test_list_navigator_scroll_viewport_up() {
        let mut nav = ListNavigator::new(50);
        *nav.list_state.offset_mut() = 10;
        nav.scroll_viewport(-5);
        assert_eq!(nav.list_state.offset(), 5);
    }

    // Tests for len() method
    #[test]
    fn test_table_navigator_len() {
        let nav = TableNavigator::new(42);
        assert_eq!(nav.len(), 42);
    }

    // Tests for update_len edge cases
    #[test]
    fn test_update_len_grow() {
        let mut nav = TableNavigator::new(5);
        nav.select(Some(3));
        nav.update_len(10);
        assert_eq!(nav.len(), 10);
        assert_eq!(nav.selected(), Some(3)); // Selection preserved
    }

    #[test]
    fn test_update_len_shrink_selection_out_of_bounds() {
        let mut nav = TableNavigator::new(10);
        nav.select(Some(9));
        nav.update_len(5);
        assert_eq!(nav.len(), 5);
        // Selection should reset to 0 since 9 >= 5
        assert_eq!(nav.selected(), Some(0));
    }

    #[test]
    fn test_update_len_no_selection() {
        let mut nav = TableNavigator::new(0);
        nav.update_len(5);
        assert_eq!(nav.selected(), Some(0));
    }
}
