use std::collections::HashMap;

use color_eyre::Result;
use color_eyre::eyre;
use rusqlite::Connection;
use rust_decimal::Decimal;

use crate::models::CategoryTarget;

pub fn load_category_order(conn: &Connection) -> Result<Vec<String>> {
    Ok(shellout_core::db::load_category_order(conn)?)
}

pub fn save_category_order(conn: &Connection, categories: &[String]) -> Result<()> {
    shellout_core::db::save_category_order(conn, categories).map_err(|e| eyre::eyre!("{e}"))
}

pub fn load_all_budgets(conn: &Connection) -> Result<HashMap<String, HashMap<String, Decimal>>> {
    Ok(shellout_core::db::load_all_budgets(conn)?)
}

pub fn save_budget(conn: &Connection, category: &str, month: &str, amount: Decimal) -> Result<()> {
    shellout_core::db::save_budget(conn, category, month, amount).map_err(|e| eyre::eyre!("{e}"))
}

pub fn delete_budget(conn: &Connection, category: &str, month: &str) -> Result<()> {
    shellout_core::db::delete_budget(conn, category, month).map_err(|e| eyre::eyre!("{e}"))
}

pub fn load_hidden_categories(conn: &Connection) -> Result<Vec<String>> {
    Ok(shellout_core::db::load_hidden_categories(conn)?)
}

pub fn hide_category(conn: &Connection, category: &str) -> Result<()> {
    shellout_core::db::hide_category(conn, category).map_err(|e| eyre::eyre!("{e}"))
}

pub fn unhide_category(conn: &Connection, category: &str) -> Result<()> {
    shellout_core::db::unhide_category(conn, category).map_err(|e| eyre::eyre!("{e}"))
}

pub fn load_ignored_categories(conn: &Connection) -> Result<Vec<String>> {
    Ok(shellout_core::db::load_ignored_categories(conn)?)
}

pub fn ignore_category(conn: &Connection, category: &str) -> Result<()> {
    shellout_core::db::ignore_category(conn, category).map_err(|e| eyre::eyre!("{e}"))
}

pub fn unignore_category(conn: &Connection, category: &str) -> Result<()> {
    shellout_core::db::unignore_category(conn, category).map_err(|e| eyre::eyre!("{e}"))
}

pub fn load_inflow_categories(conn: &Connection) -> Result<Vec<String>> {
    Ok(shellout_core::db::load_inflow_categories(conn)?)
}

pub fn add_inflow_category(conn: &Connection, category: &str) -> Result<()> {
    shellout_core::db::add_inflow_category(conn, category).map_err(|e| eyre::eyre!("{e}"))
}

pub fn remove_inflow_category(conn: &Connection, category: &str) -> Result<()> {
    shellout_core::db::remove_inflow_category(conn, category).map_err(|e| eyre::eyre!("{e}"))
}

pub fn load_category_targets(conn: &Connection) -> Result<Vec<CategoryTarget>> {
    Ok(shellout_core::db::load_category_targets(conn)?)
}

pub fn save_category_target(conn: &Connection, target: &CategoryTarget) -> Result<()> {
    shellout_core::db::save_category_target(conn, target).map_err(|e| eyre::eyre!("{e}"))
}

pub fn delete_category_target(conn: &Connection, id: &str) -> Result<()> {
    shellout_core::db::delete_category_target(conn, id).map_err(|e| eyre::eyre!("{e}"))
}

#[cfg(test)]
mod tests;
