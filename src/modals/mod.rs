use crossterm::event::KeyEvent;
use ratatui::{
    layout::Rect,
    style::{Color, Style, Stylize},
    widgets::{Block, Borders, Clear},
    Frame,
};

use crate::action::Action;
use crate::state::AppState;

pub enum ModalResult {
    Continue,
    Close,
    Action(Action),
}

pub trait Modal {
    fn handle_key(&mut self, key: KeyEvent, state: &AppState) -> ModalResult;
    fn render(&self, frame: &mut Frame, area: Rect, state: &AppState);
    fn help_text(&self) -> &'static str;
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

pub mod category_picker;
pub mod reconciliation;
pub mod text_editor;
pub mod allowance_editor;
pub mod schedule_editor;
pub mod transaction_matcher;
pub mod target_editor;
pub mod transaction_search;
pub mod category_search;
pub mod similar_transactions;
pub mod help;
pub mod confirm;

pub use category_picker::CategoryPickerModal;
pub use reconciliation::ReconciliationModal;
pub use text_editor::{TextEditorModal, TextEditorKind};
pub use allowance_editor::AllowanceEditorModal;
pub use schedule_editor::ScheduleEditorModal;
pub use transaction_matcher::TransactionMatcherModal;
pub use target_editor::TargetEditorModal;
pub use transaction_search::TransactionSearchModal;
pub use category_search::CategorySearchModal;
pub use similar_transactions::SimilarTransactionsModal;
pub use help::HelpModal;
pub use confirm::ConfirmModal;
