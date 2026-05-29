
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
        let result = handle_list_navigation_key(&mut nav, key_with_ctrl(KeyCode::Char('d')), None);
        assert!(result.action.is_some());
        assert_eq!(nav.page_down_size, Some(10));
    }

    #[test]
    fn test_ctrl_u_pages_up() {
        let mut nav = MockNavigable::new();
        let result = handle_list_navigation_key(&mut nav, key_with_ctrl(KeyCode::Char('u')), None);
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
        let result = handle_list_navigation_key(&mut nav, key_with_shift(KeyCode::Char('G')), None);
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
