use ratatui::{
    Frame,
    layout::Rect,
    widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use crate::state::AppState;

pub trait Component {
    fn render(&mut self, frame: &mut Frame, area: Rect, state: &AppState, focused: bool);
}

/// Render a vertical scrollbar on the right edge of a bordered table.
///
/// Uses the standard `↑`/`↓` arrow glyphs and positions the scrollbar inside
/// the table's right border, skipping the corner cells. All scrollable
/// tables in the TUI share this exact appearance and placement.
pub fn render_vertical_scrollbar(frame: &mut Frame, area: Rect, scroll_state: &mut ScrollbarState) {
    let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(Some("↑"))
        .end_symbol(Some("↓"));

    let scrollbar_area = Rect {
        x: area.right().saturating_sub(1),
        y: area.y + 1,
        width: 1,
        height: area.height.saturating_sub(2),
    };

    frame.render_stateful_widget(scrollbar, scrollbar_area, scroll_state);
}

pub mod account_panel;
pub mod budget;
pub mod footer;
pub mod schedule;
pub mod settings;
pub mod transactions;

pub use account_panel::{AccountPanel, ViewSelection};
pub use budget::{BudgetView, CategorySum, calculate_cleared_accounts};
pub use footer::Footer;
pub use schedule::ScheduleView;
pub use settings::SettingsView;
pub use transactions::{ColumnVisibility, TransactionsView};
