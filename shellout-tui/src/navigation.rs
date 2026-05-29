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
mod tests;
