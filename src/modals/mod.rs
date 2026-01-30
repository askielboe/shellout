use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
};

use crate::action::Action;
use crate::input::TextInput;
use crate::state::AppState;

pub enum ModalResult {
    Continue,
    Close,
    Action(Action),
}

pub trait Modal {
    fn handle_key(&mut self, key: KeyEvent, state: &AppState) -> ModalResult;
    fn handle_mouse_scroll(&mut self, _delta: i16) {}
    fn render(&self, frame: &mut Frame, area: Rect, state: &AppState);
    fn help_text(&self) -> &'static str;
}

pub trait SearchItem {
    fn search_score(&self, query: &str) -> Option<u32>;
    fn to_list_item(&self) -> ListItem<'static>;
    fn original_index(&self) -> usize;
}

pub struct SearchModal<T: SearchItem> {
    input: TextInput,
    items: Vec<T>,
    filtered: Vec<usize>,
    list_state: ListState,
    title: &'static str,
    width: u16,
    height: u16,
    help: &'static str,
    make_action: fn(usize) -> Action,
}

impl<T: SearchItem> SearchModal<T> {
    pub fn new(
        items: Vec<T>,
        title: &'static str,
        width: u16,
        height: u16,
        help: &'static str,
        make_action: fn(usize) -> Action,
    ) -> Self {
        let filtered: Vec<usize> = (0..items.len()).collect();
        let mut list_state = ListState::default();
        if !filtered.is_empty() {
            list_state.select(Some(0));
        }
        Self {
            input: TextInput::default(),
            items,
            filtered,
            list_state,
            title,
            width,
            height,
            help,
            make_action,
        }
    }

    fn update_filter(&mut self) {
        let query = &self.input.text;
        if query.is_empty() {
            self.filtered = (0..self.items.len()).collect();
            if self.filtered.is_empty() {
                self.list_state.select(None);
            } else {
                self.list_state.select(Some(0));
            }
            return;
        }
        let mut scored: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| item.search_score(query).map(|s| (i, s)))
            .collect();

        scored.sort_by(|a, b| b.1.cmp(&a.1));
        self.filtered = scored.into_iter().map(|(i, _)| i).collect();

        if self.filtered.is_empty() {
            self.list_state.select(None);
        } else {
            self.list_state.select(Some(0));
        }
    }

    fn next(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1) % self.filtered.len(),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn previous(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => {
                if i == 0 {
                    self.filtered.len() - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn selected_original_index(&self) -> Option<usize> {
        self.list_state.selected().and_then(|i| {
            self.filtered
                .get(i)
                .and_then(|&idx| self.items.get(idx).map(|item| item.original_index()))
        })
    }

    #[cfg(test)]
    pub fn filtered(&self) -> &[usize] {
        &self.filtered
    }

    #[cfg(test)]
    pub fn selected(&self) -> Option<usize> {
        self.list_state.selected()
    }

    #[cfg(test)]
    pub fn items(&self) -> &[T] {
        &self.items
    }

    #[cfg(test)]
    pub fn set_query(&mut self, query: &str) {
        self.input.text = query.to_string();
        self.update_filter();
    }

    #[cfg(test)]
    pub fn nav_next(&mut self) {
        self.next();
    }

    #[cfg(test)]
    pub fn nav_previous(&mut self) {
        self.previous();
    }
}

impl<T: SearchItem> Modal for SearchModal<T> {
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Enter => {
                if let Some(idx) = self.selected_original_index() {
                    ModalResult::Action((self.make_action)(idx))
                } else {
                    ModalResult::Close
                }
            }
            KeyCode::Down | KeyCode::Tab => {
                self.next();
                ModalResult::Continue
            }
            KeyCode::Up | KeyCode::BackTab => {
                self.previous();
                ModalResult::Continue
            }
            _ => {
                self.input.handle_key(key.code);
                self.update_filter();
                ModalResult::Continue
            }
        }
    }

    fn handle_mouse_scroll(&mut self, delta: i16) {
        crate::navigation::scroll_list_viewport(
            &mut self.list_state,
            delta,
            self.filtered.len(),
            self.height.saturating_sub(6) as usize,
        );
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let inner = render_popup_frame(
            frame,
            area,
            self.width,
            self.height,
            self.title,
            Color::Cyan,
        );

        let layout = Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).split(inner);

        let input_block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(Color::Yellow))
            .title(" Search ");

        let input_text = Paragraph::new(self.input.text.as_str()).block(input_block);
        frame.render_widget(input_text, layout[0]);

        let cursor_x = layout[0].x + 1 + self.input.cursor_display_offset() as u16;
        let cursor_y = layout[0].y + 1;
        frame.set_cursor_position((cursor_x, cursor_y));

        let max_items = layout[1].height.saturating_sub(0) as usize;
        let items: Vec<ListItem> = self
            .filtered
            .iter()
            .take(max_items)
            .filter_map(|&i| self.items.get(i))
            .map(|item| item.to_list_item())
            .collect();

        let list = List::new(items)
            .highlight_style(
                Style::new()
                    .add_modifier(Modifier::REVERSED)
                    .fg(Color::Cyan),
            )
            .highlight_symbol("> ");

        frame.render_stateful_widget(list, layout[1], &mut self.list_state.clone());
    }

    fn help_text(&self) -> &'static str {
        self.help
    }
}

pub fn render_popup_frame(
    frame: &mut Frame,
    area: Rect,
    width: u16,
    height: u16,
    title: &str,
    border_color: Color,
) -> Rect {
    let popup_width = width.min(area.width.saturating_sub(4));
    let popup_height = height.min(area.height.saturating_sub(4));

    let popup_area = Rect {
        x: (area.width - popup_width) / 2,
        y: (area.height - popup_height) / 2,
        width: popup_width,
        height: popup_height,
    };

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(border_color))
        .title(title)
        .title_style(Style::new().bold().fg(border_color));

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    inner
}

pub struct OptionPickerModal<F>
where
    F: Fn(usize) -> Action,
{
    selected: usize,
    options: &'static [&'static str],
    title: String,
    color: Color,
    width: u16,
    height: u16,
    make_action: F,
    help: &'static str,
}

impl<F> OptionPickerModal<F>
where
    F: Fn(usize) -> Action,
{
    pub fn new(
        options: &'static [&'static str],
        title: String,
        color: Color,
        width: u16,
        height: u16,
        help: &'static str,
        make_action: F,
    ) -> Self {
        Self {
            selected: 0,
            options,
            title,
            color,
            width,
            height,
            make_action,
            help,
        }
    }

    fn next(&mut self) {
        if self.selected + 1 < self.options.len() {
            self.selected += 1;
        }
    }

    fn previous(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    #[cfg(test)]
    pub fn selected(&self) -> usize {
        self.selected
    }

    #[cfg(test)]
    pub fn set_selected(&mut self, selected: usize) {
        self.selected = selected;
    }
}

impl<F> Modal for OptionPickerModal<F>
where
    F: Fn(usize) -> Action,
{
    fn handle_key(&mut self, key: KeyEvent, _state: &AppState) -> ModalResult {
        match key.code {
            KeyCode::Esc => ModalResult::Close,
            KeyCode::Up | KeyCode::Char('k') => {
                self.previous();
                ModalResult::Continue
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.next();
                ModalResult::Continue
            }
            KeyCode::Char(c) if c.is_ascii_digit() => {
                let idx = c
                    .to_digit(10)
                    .expect("is_ascii_digit guard ensures valid digit")
                    as usize;
                if idx >= 1 && idx <= self.options.len() {
                    return ModalResult::Action((self.make_action)(idx - 1));
                }
                ModalResult::Continue
            }
            KeyCode::Enter => ModalResult::Action((self.make_action)(self.selected)),
            _ => ModalResult::Continue,
        }
    }

    fn render(&self, frame: &mut Frame, area: Rect, _state: &AppState) {
        let inner = render_popup_frame(
            frame,
            area,
            self.width,
            self.height,
            &self.title,
            self.color,
        );

        for (i, label) in self.options.iter().enumerate() {
            let style = if i == self.selected {
                Style::new()
                    .fg(Color::Black)
                    .bg(self.color)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(Color::White)
            };

            let text = format!(" {}. {} ", i + 1, label);
            frame.render_widget(
                Paragraph::new(text).style(style),
                Rect {
                    x: inner.x,
                    y: inner.y + i as u16,
                    width: inner.width,
                    height: 1,
                },
            );
        }
    }

    fn help_text(&self) -> &'static str {
        self.help
    }
}

pub mod budget_editor;
pub mod bulk_budget_picker;
pub mod category_delete_picker;
pub mod category_picker;
pub mod category_search;
pub mod confirm;
pub mod help;
pub mod schedule_editor;
pub mod scrollable_text;
pub mod similar_transactions;
pub mod target_editor;
pub mod text_editor;
pub mod transaction_matcher;
pub mod transaction_search;

pub use budget_editor::BudgetEditorModal;
pub use bulk_budget_picker::BulkBudgetPickerModal;
pub use category_delete_picker::CategoryDeletePickerModal;
pub use category_picker::CategoryPickerModal;
pub use category_search::CategorySearchModal;
pub use confirm::ConfirmModal;
pub use help::{budget_help, keybindings_help};
pub use schedule_editor::ScheduleEditorModal;
pub use scrollable_text::ScrollableTextModal;
pub use similar_transactions::SimilarTransactionsModal;
pub use target_editor::TargetEditorModal;
pub use text_editor::{TextEditorKind, TextEditorModal};
pub use transaction_matcher::TransactionMatcherModal;
pub use transaction_search::TransactionSearchModal;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picker::fuzzy_score;

    struct TestItem {
        index: usize,
        text: String,
    }

    impl SearchItem for TestItem {
        fn search_score(&self, query: &str) -> Option<u32> {
            fuzzy_score(query, &self.text)
        }

        fn to_list_item(&self) -> ListItem<'static> {
            ListItem::new(self.text.clone())
        }

        fn original_index(&self) -> usize {
            self.index
        }
    }

    fn make_item(index: usize, text: &str) -> TestItem {
        TestItem {
            index,
            text: text.to_string(),
        }
    }

    fn make_modal(items: Vec<TestItem>) -> SearchModal<TestItem> {
        SearchModal::new(
            items,
            " Test ",
            50,
            20,
            "test help",
            Action::JumpToTransaction,
        )
    }

    #[test]
    fn test_new_empty() {
        let modal = make_modal(vec![]);
        assert!(modal.filtered().is_empty());
        assert!(modal.selected().is_none());
    }

    #[test]
    fn test_new_selects_first() {
        let modal = make_modal(vec![make_item(0, "A"), make_item(1, "B")]);
        assert_eq!(modal.filtered().len(), 2);
        assert_eq!(modal.selected(), Some(0));
    }

    #[test]
    fn test_filter_narrows_results() {
        let mut modal = make_modal(vec![
            make_item(0, "Apple"),
            make_item(1, "Banana"),
            make_item(2, "Apricot"),
        ]);
        modal.set_query("ap");
        assert_eq!(modal.filtered().len(), 2);
        assert!(modal.filtered().contains(&0));
        assert!(modal.filtered().contains(&2));
        assert!(!modal.filtered().contains(&1));
    }

    #[test]
    fn test_filter_empty_query_shows_all() {
        let mut modal = make_modal(vec![make_item(0, "Apple"), make_item(1, "Banana")]);
        modal.set_query("ap");
        assert_eq!(modal.filtered().len(), 1);
        modal.set_query("");
        assert_eq!(modal.filtered().len(), 2);
    }

    #[test]
    fn test_filter_no_matches() {
        let mut modal = make_modal(vec![make_item(0, "Apple")]);
        modal.set_query("xyz");
        assert!(modal.filtered().is_empty());
        assert!(modal.selected().is_none());
    }

    #[test]
    fn test_filter_resets_selection_to_first() {
        let mut modal = make_modal(vec![
            make_item(0, "Apple"),
            make_item(1, "Banana"),
            make_item(2, "Cherry"),
        ]);
        modal.nav_next();
        modal.nav_next();
        assert_eq!(modal.selected(), Some(2));
        modal.set_query("a");
        assert_eq!(modal.selected(), Some(0));
    }

    #[test]
    fn test_next_wraps_around() {
        let mut modal = make_modal(vec![
            make_item(0, "A"),
            make_item(1, "B"),
            make_item(2, "C"),
        ]);
        assert_eq!(modal.selected(), Some(0));
        modal.nav_next();
        assert_eq!(modal.selected(), Some(1));
        modal.nav_next();
        assert_eq!(modal.selected(), Some(2));
        modal.nav_next();
        assert_eq!(modal.selected(), Some(0));
    }

    #[test]
    fn test_previous_wraps_around() {
        let mut modal = make_modal(vec![
            make_item(0, "A"),
            make_item(1, "B"),
            make_item(2, "C"),
        ]);
        assert_eq!(modal.selected(), Some(0));
        modal.nav_previous();
        assert_eq!(modal.selected(), Some(2));
        modal.nav_previous();
        assert_eq!(modal.selected(), Some(1));
    }

    #[test]
    fn test_navigation_empty_list_noop() {
        let mut modal = make_modal(vec![]);
        modal.nav_next();
        assert!(modal.selected().is_none());
        modal.nav_previous();
        assert!(modal.selected().is_none());
    }

    #[test]
    fn test_navigation_single_item() {
        let mut modal = make_modal(vec![make_item(0, "A")]);
        assert_eq!(modal.selected(), Some(0));
        modal.nav_next();
        assert_eq!(modal.selected(), Some(0));
        modal.nav_previous();
        assert_eq!(modal.selected(), Some(0));
    }

    #[test]
    fn test_selected_original_index() {
        let mut modal = make_modal(vec![
            make_item(10, "A"),
            make_item(20, "B"),
            make_item(30, "C"),
        ]);
        assert_eq!(modal.selected_original_index(), Some(10));
        modal.nav_next();
        assert_eq!(modal.selected_original_index(), Some(20));
        modal.nav_next();
        assert_eq!(modal.selected_original_index(), Some(30));
    }

    #[test]
    fn test_selected_original_index_after_filter() {
        let mut modal = make_modal(vec![
            make_item(10, "Apple"),
            make_item(20, "Banana"),
            make_item(30, "Apricot"),
        ]);
        modal.set_query("ap");
        let idx = modal.selected_original_index().unwrap();
        assert!(idx == 10 || idx == 30);
    }

    #[test]
    fn test_selected_original_index_empty() {
        let modal = make_modal(vec![]);
        assert!(modal.selected_original_index().is_none());
    }

    #[test]
    fn test_handle_key_esc_closes() {
        let mut modal = make_modal(vec![make_item(0, "A")]);
        let result = modal.handle_key(KeyEvent::from(KeyCode::Esc), &crate::app::dummy_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_handle_key_enter_returns_action() {
        let mut modal = make_modal(vec![make_item(42, "Test")]);
        let result = modal.handle_key(KeyEvent::from(KeyCode::Enter), &crate::app::dummy_state());
        assert!(matches!(
            result,
            ModalResult::Action(Action::JumpToTransaction(42))
        ));
    }

    #[test]
    fn test_handle_key_enter_empty_closes() {
        let mut modal = make_modal(vec![]);
        let result = modal.handle_key(KeyEvent::from(KeyCode::Enter), &crate::app::dummy_state());
        assert!(matches!(result, ModalResult::Close));
    }

    #[test]
    fn test_handle_key_down_navigates() {
        let mut modal = make_modal(vec![make_item(0, "A"), make_item(1, "B")]);
        assert_eq!(modal.selected(), Some(0));
        modal.handle_key(KeyEvent::from(KeyCode::Down), &crate::app::dummy_state());
        assert_eq!(modal.selected(), Some(1));
    }

    #[test]
    fn test_handle_key_up_navigates() {
        let mut modal = make_modal(vec![make_item(0, "A"), make_item(1, "B")]);
        modal.handle_key(KeyEvent::from(KeyCode::Up), &crate::app::dummy_state());
        assert_eq!(modal.selected(), Some(1));
    }

    #[test]
    fn test_handle_key_tab_navigates() {
        let mut modal = make_modal(vec![make_item(0, "A"), make_item(1, "B")]);
        modal.handle_key(KeyEvent::from(KeyCode::Tab), &crate::app::dummy_state());
        assert_eq!(modal.selected(), Some(1));
    }

    #[test]
    fn test_handle_key_backtab_navigates() {
        let mut modal = make_modal(vec![make_item(0, "A"), make_item(1, "B")]);
        modal.handle_key(KeyEvent::from(KeyCode::BackTab), &crate::app::dummy_state());
        assert_eq!(modal.selected(), Some(1));
    }

    #[test]
    fn test_handle_key_char_updates_filter() {
        let mut modal = make_modal(vec![make_item(0, "Apple"), make_item(1, "Banana")]);
        assert_eq!(modal.filtered().len(), 2);
        modal.handle_key(
            KeyEvent::from(KeyCode::Char('b')),
            &crate::app::dummy_state(),
        );
        assert_eq!(modal.filtered().len(), 1);
        assert_eq!(modal.filtered()[0], 1);
    }
}
