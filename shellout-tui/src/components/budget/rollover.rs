// Re-export from shellout-core (used by other modules and tests)
#[allow(unused_imports)]
pub use shellout_core::rollover::RolloverResult;
pub use shellout_core::rollover::calculate_rollover_for_month;

#[cfg(test)]
mod tests;
