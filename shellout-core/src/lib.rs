pub mod calculations;
pub mod db;
pub mod matching;
pub mod models;
pub mod month_utils;
pub mod recurring;
pub mod rollover;
pub mod stats;
pub mod suggestion;
pub mod sync;

use std::collections::HashMap;
use std::str::FromStr;

use rust_decimal::Decimal;

use calculations::{CategorySumsContext, calculate_monthly_totals, create_category_sums};
use models::{CategorySum, CategoryTarget, ScheduledTransaction, Transaction};
use rollover::{RolloverResult, calculate_rollover_for_month};

uniffi::setup_scaffolding!();

// Bridge rust_decimal::Decimal as String across FFI (lossless conversion)
uniffi::custom_type!(Decimal, String, {
    remote,
    lower: |d| d.to_string(),
    try_lift: |s| Decimal::from_str(&s).map_err(|e| e.into()),
});

/// Result of calculating budget data for a single month.
#[derive(uniffi::Record)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BudgetMonthResult {
    /// Per-category budget summaries
    pub category_sums: Vec<CategorySum>,
    /// Rollover data from prior months
    pub rollover: RolloverResult,
}

/// Calculates budget data for a single month.
///
/// This is the primary entry point for consumers (e.g., iOS via FFI).
/// It orchestrates monthly totals, rollovers, and category sums into
/// a single call, returning per-category summaries and rollover data.
#[uniffi::export]
pub fn calculate_budget_for_month(
    transactions: Vec<Transaction>,
    archived_accounts: Vec<String>,
    all_budgets: HashMap<String, HashMap<String, Decimal>>,
    schedules: Vec<ScheduledTransaction>,
    targets: Vec<CategoryTarget>,
    inflow_categories: Vec<String>,
    budget_start_date: Option<String>,
    month: String,
    today_month: String,
) -> BudgetMonthResult {
    let budget_start = budget_start_date.as_deref();
    let category_map =
        calculate_monthly_totals(&transactions, &month, &archived_accounts, budget_start);
    let budgets = all_budgets.get(month.as_str()).cloned().unwrap_or_default();
    let rollover_result = calculate_rollover_for_month(
        &transactions,
        &archived_accounts,
        &all_budgets,
        budget_start,
        &inflow_categories,
        &schedules,
        &month,
    );
    let ctx = CategorySumsContext {
        month: &month,
        budgets: &budgets,
        transactions: &transactions,
        archived: &archived_accounts,
        budget_start_date: budget_start,
        rollovers: &rollover_result.rollovers,
        schedules: &schedules,
        targets: &targets,
        today_month: &today_month,
    };
    let sums = create_category_sums(category_map, &ctx);
    BudgetMonthResult {
        category_sums: sums,
        rollover: rollover_result,
    }
}
