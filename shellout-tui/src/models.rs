// Re-export shared types from shellout-core
pub use shellout_core::models::{
    Account, CategoryTarget, Recurrence, ScheduledTransaction, Transaction,
};

#[cfg(test)]
mod tests;
