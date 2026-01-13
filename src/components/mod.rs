use color_eyre::Result;
use crossterm::event::KeyEvent;
use ratatui::{layout::Rect, Frame};

use crate::action::Action;
use crate::state::AppState;

pub trait Component {
    fn handle_key(&mut self, key: KeyEvent, state: &AppState) -> Action;

    fn update(&mut self, action: &Action, state: &mut AppState) -> Result<Option<Action>>;

    fn render(&self, frame: &mut Frame, area: Rect, state: &AppState, focused: bool);

    fn help_text(&self) -> &'static str {
        ""
    }
}

pub mod account_panel;
pub mod budget;
pub mod footer;
pub mod schedule;
pub mod transactions;

pub use account_panel::AccountPanel;
pub use budget::BudgetView;
pub use footer::Footer;
pub use schedule::ScheduleView;
pub use transactions::TransactionsView;
