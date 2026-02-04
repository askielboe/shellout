use std::collections::HashMap;

use color_eyre::Result;
use rusqlite::{Connection, params};
use rust_decimal::Decimal;

use crate::models::{CategoryTarget, Recurrence};

use super::helpers::{
    add_to_string_set, decimal_from_db, decimal_to_db, load_order, load_string_set,
    remove_from_string_set, save_order,
};

pub fn load_category_order(conn: &Connection) -> Result<Vec<String>> {
    load_order(conn, "category_order", "category_name")
}

pub fn save_category_order(conn: &Connection, categories: &[String]) -> Result<()> {
    save_order(conn, "category_order", "category_name", categories)
}

pub fn load_all_budgets(conn: &Connection) -> Result<HashMap<String, HashMap<String, Decimal>>> {
    let mut stmt = conn.prepare("SELECT month, category_name, amount FROM budget_allowances")?;
    let mut result: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            decimal_from_db(row.get(2)?),
        ))
    })?;
    for row in rows {
        let (month, category, amount) = row?;
        result.entry(month).or_default().insert(category, amount);
    }
    Ok(result)
}

pub fn save_budget(conn: &Connection, category: &str, month: &str, amount: Decimal) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO budget_allowances (category_name, month, amount) VALUES (?1, ?2, ?3)",
        params![category, month, decimal_to_db(amount)],
    )?;
    Ok(())
}

pub fn delete_budget(conn: &Connection, category: &str, month: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM budget_allowances WHERE category_name = ?1 AND month = ?2",
        params![category, month],
    )?;
    Ok(())
}

pub fn load_hidden_categories(conn: &Connection) -> Result<Vec<String>> {
    load_string_set(conn, "hidden_categories", "category_name")
}

pub fn hide_category(conn: &Connection, category: &str) -> Result<()> {
    add_to_string_set(conn, "hidden_categories", "category_name", category)
}

pub fn unhide_category(conn: &Connection, category: &str) -> Result<()> {
    remove_from_string_set(conn, "hidden_categories", "category_name", category)
}

pub fn load_ignored_categories(conn: &Connection) -> Result<Vec<String>> {
    load_string_set(conn, "ignored_categories", "category_name")
}

pub fn ignore_category(conn: &Connection, category: &str) -> Result<()> {
    add_to_string_set(conn, "ignored_categories", "category_name", category)
}

pub fn unignore_category(conn: &Connection, category: &str) -> Result<()> {
    remove_from_string_set(conn, "ignored_categories", "category_name", category)
}

pub fn load_inflow_categories(conn: &Connection) -> Result<Vec<String>> {
    load_string_set(conn, "inflow_categories", "category_name")
}

pub fn add_inflow_category(conn: &Connection, category: &str) -> Result<()> {
    add_to_string_set(conn, "inflow_categories", "category_name", category)
}

pub fn remove_inflow_category(conn: &Connection, category: &str) -> Result<()> {
    remove_from_string_set(conn, "inflow_categories", "category_name", category)
}

pub fn load_category_targets(conn: &Connection) -> Result<Vec<CategoryTarget>> {
    let mut stmt = conn.prepare(
        "SELECT id, category_name, target_amount, target_date, saved_amount, created_at, recurrence
         FROM category_targets ORDER BY target_date ASC",
    )?;

    let targets = stmt
        .query_map([], |row| {
            let recurrence_str: Option<String> = row.get(6)?;
            Ok(CategoryTarget {
                id: row.get(0)?,
                category_name: row.get(1)?,
                target_amount: decimal_from_db(row.get(2)?),
                target_date: row.get(3)?,
                saved_amount: decimal_from_db(row.get(4)?),
                created_at: row.get(5)?,
                recurrence: recurrence_str.and_then(|s| Recurrence::from_db_string(&s)),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(targets)
}

pub fn save_category_target(conn: &Connection, target: &CategoryTarget) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO category_targets
         (id, category_name, target_amount, target_date, saved_amount, created_at, recurrence)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            target.id,
            target.category_name,
            decimal_to_db(target.target_amount),
            target.target_date,
            decimal_to_db(target.saved_amount),
            target.created_at,
            target.recurrence.map(|r| r.to_db_string())
        ],
    )?;
    Ok(())
}

pub fn delete_category_target(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM category_targets WHERE id = ?1", params![id])?;
    Ok(())
}
