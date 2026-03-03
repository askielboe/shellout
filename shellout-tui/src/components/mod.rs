use ratatui::{Frame, layout::Rect};

use crate::state::AppState;

pub trait Component {
    fn render(&mut self, frame: &mut Frame, area: Rect, state: &AppState, focused: bool);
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
