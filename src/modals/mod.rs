use crossterm::event::KeyEvent;
use ratatui::{layout::Rect, Frame};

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
