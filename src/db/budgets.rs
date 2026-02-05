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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;
    use rust_decimal_macros::dec;

    fn setup_test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_db(&conn).unwrap();
        conn
    }

    // Category order tests
    #[test]
    fn test_load_category_order_empty() {
        let conn = setup_test_db();
        let order = load_category_order(&conn).unwrap();
        assert!(order.is_empty());
    }

    #[test]
    fn test_save_and_load_category_order() {
        let conn = setup_test_db();
        let categories = vec![
            "Food".to_string(),
            "Transport".to_string(),
            "Bills".to_string(),
        ];
        save_category_order(&conn, &categories).unwrap();
        let loaded = load_category_order(&conn).unwrap();
        assert_eq!(loaded, categories);
    }

    #[test]
    fn test_save_category_order_replaces_existing() {
        let conn = setup_test_db();
        save_category_order(&conn, &["A".to_string(), "B".to_string()]).unwrap();
        save_category_order(&conn, &["X".to_string(), "Y".to_string(), "Z".to_string()]).unwrap();
        let loaded = load_category_order(&conn).unwrap();
        assert_eq!(loaded, vec!["X", "Y", "Z"]);
    }

    // Budget tests
    #[test]
    fn test_load_all_budgets_empty() {
        let conn = setup_test_db();
        let budgets = load_all_budgets(&conn).unwrap();
        assert!(budgets.is_empty());
    }

    #[test]
    fn test_save_and_load_budget() {
        let conn = setup_test_db();
        save_budget(&conn, "Food", "2025-01", dec!(500)).unwrap();
        let budgets = load_all_budgets(&conn).unwrap();
        assert_eq!(budgets.len(), 1);
        assert_eq!(budgets["2025-01"]["Food"], dec!(500));
    }

    #[test]
    fn test_save_budget_multiple_categories_and_months() {
        let conn = setup_test_db();
        save_budget(&conn, "Food", "2025-01", dec!(500)).unwrap();
        save_budget(&conn, "Transport", "2025-01", dec!(200)).unwrap();
        save_budget(&conn, "Food", "2025-02", dec!(550)).unwrap();

        let budgets = load_all_budgets(&conn).unwrap();
        assert_eq!(budgets.len(), 2);
        assert_eq!(budgets["2025-01"]["Food"], dec!(500));
        assert_eq!(budgets["2025-01"]["Transport"], dec!(200));
        assert_eq!(budgets["2025-02"]["Food"], dec!(550));
    }

    #[test]
    fn test_save_budget_replaces_existing() {
        let conn = setup_test_db();
        save_budget(&conn, "Food", "2025-01", dec!(500)).unwrap();
        save_budget(&conn, "Food", "2025-01", dec!(600)).unwrap();
        let budgets = load_all_budgets(&conn).unwrap();
        assert_eq!(budgets["2025-01"]["Food"], dec!(600));
    }

    #[test]
    fn test_delete_budget() {
        let conn = setup_test_db();
        save_budget(&conn, "Food", "2025-01", dec!(500)).unwrap();
        save_budget(&conn, "Transport", "2025-01", dec!(200)).unwrap();

        delete_budget(&conn, "Food", "2025-01").unwrap();

        let budgets = load_all_budgets(&conn).unwrap();
        assert!(!budgets["2025-01"].contains_key("Food"));
        assert_eq!(budgets["2025-01"]["Transport"], dec!(200));
    }

    #[test]
    fn test_delete_budget_nonexistent() {
        let conn = setup_test_db();
        // Should not error when deleting nonexistent budget
        let result = delete_budget(&conn, "Food", "2025-01");
        assert!(result.is_ok());
    }

    // Hidden categories tests
    #[test]
    fn test_load_hidden_categories_empty() {
        let conn = setup_test_db();
        let hidden = load_hidden_categories(&conn).unwrap();
        assert!(hidden.is_empty());
    }

    #[test]
    fn test_hide_and_load_categories() {
        let conn = setup_test_db();
        hide_category(&conn, "Food").unwrap();
        hide_category(&conn, "Bills").unwrap();
        let hidden = load_hidden_categories(&conn).unwrap();
        assert_eq!(hidden.len(), 2);
        assert!(hidden.contains(&"Food".to_string()));
        assert!(hidden.contains(&"Bills".to_string()));
    }

    #[test]
    fn test_hide_category_idempotent() {
        let conn = setup_test_db();
        hide_category(&conn, "Food").unwrap();
        hide_category(&conn, "Food").unwrap();
        let hidden = load_hidden_categories(&conn).unwrap();
        assert_eq!(hidden.len(), 1);
    }

    #[test]
    fn test_unhide_category() {
        let conn = setup_test_db();
        hide_category(&conn, "Food").unwrap();
        hide_category(&conn, "Bills").unwrap();
        unhide_category(&conn, "Food").unwrap();
        let hidden = load_hidden_categories(&conn).unwrap();
        assert_eq!(hidden.len(), 1);
        assert!(!hidden.contains(&"Food".to_string()));
        assert!(hidden.contains(&"Bills".to_string()));
    }

    // Ignored categories tests
    #[test]
    fn test_load_ignored_categories_empty() {
        let conn = setup_test_db();
        let ignored = load_ignored_categories(&conn).unwrap();
        assert!(ignored.is_empty());
    }

    #[test]
    fn test_ignore_and_load_categories() {
        let conn = setup_test_db();
        ignore_category(&conn, "Transfers").unwrap();
        let ignored = load_ignored_categories(&conn).unwrap();
        assert_eq!(ignored, vec!["Transfers"]);
    }

    #[test]
    fn test_unignore_category() {
        let conn = setup_test_db();
        ignore_category(&conn, "Transfers").unwrap();
        ignore_category(&conn, "Internal").unwrap();
        unignore_category(&conn, "Transfers").unwrap();
        let ignored = load_ignored_categories(&conn).unwrap();
        assert_eq!(ignored.len(), 1);
        assert!(ignored.contains(&"Internal".to_string()));
    }

    // Inflow categories tests
    #[test]
    fn test_load_inflow_categories_empty() {
        let conn = setup_test_db();
        let inflow = load_inflow_categories(&conn).unwrap();
        assert!(inflow.is_empty());
    }

    #[test]
    fn test_add_and_load_inflow_categories() {
        let conn = setup_test_db();
        add_inflow_category(&conn, "Salary").unwrap();
        add_inflow_category(&conn, "Interest").unwrap();
        let inflow = load_inflow_categories(&conn).unwrap();
        assert_eq!(inflow.len(), 2);
        assert!(inflow.contains(&"Salary".to_string()));
        assert!(inflow.contains(&"Interest".to_string()));
    }

    #[test]
    fn test_remove_inflow_category() {
        let conn = setup_test_db();
        add_inflow_category(&conn, "Salary").unwrap();
        add_inflow_category(&conn, "Interest").unwrap();
        remove_inflow_category(&conn, "Salary").unwrap();
        let inflow = load_inflow_categories(&conn).unwrap();
        assert_eq!(inflow, vec!["Interest"]);
    }

    // Category targets tests
    #[test]
    fn test_load_category_targets_empty() {
        let conn = setup_test_db();
        let targets = load_category_targets(&conn).unwrap();
        assert!(targets.is_empty());
    }

    #[test]
    fn test_save_and_load_category_target() {
        let conn = setup_test_db();
        let target = CategoryTarget {
            id: "target-vacation".to_string(),
            category_name: "Vacation".to_string(),
            target_amount: dec!(5000),
            target_date: "2025-12".to_string(),
            saved_amount: dec!(1000),
            created_at: "2025-01-01".to_string(),
            recurrence: None,
        };
        save_category_target(&conn, &target).unwrap();
        let targets = load_category_targets(&conn).unwrap();
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].id, "target-vacation");
        assert_eq!(targets[0].category_name, "Vacation");
        assert_eq!(targets[0].target_amount, dec!(5000));
        assert_eq!(targets[0].target_date, "2025-12");
        assert_eq!(targets[0].saved_amount, dec!(1000));
        assert!(targets[0].recurrence.is_none());
    }

    #[test]
    fn test_save_category_target_with_recurrence() {
        let conn = setup_test_db();
        let target = CategoryTarget {
            id: "target-rent".to_string(),
            category_name: "Rent".to_string(),
            target_amount: dec!(1500),
            target_date: "2025-02".to_string(),
            saved_amount: dec!(0),
            created_at: "2025-01-01".to_string(),
            recurrence: Some(Recurrence::Monthly(1)),
        };
        save_category_target(&conn, &target).unwrap();
        let targets = load_category_targets(&conn).unwrap();
        assert_eq!(targets[0].recurrence, Some(Recurrence::Monthly(1)));
    }

    #[test]
    fn test_save_category_target_replaces_existing() {
        let conn = setup_test_db();
        let target1 = CategoryTarget {
            id: "target-vacation".to_string(),
            category_name: "Vacation".to_string(),
            target_amount: dec!(5000),
            target_date: "2025-12".to_string(),
            saved_amount: dec!(0),
            created_at: "2025-01-01".to_string(),
            recurrence: None,
        };
        let target2 = CategoryTarget {
            id: "target-vacation".to_string(),
            category_name: "Vacation".to_string(),
            target_amount: dec!(6000),
            target_date: "2025-12".to_string(),
            saved_amount: dec!(2000),
            created_at: "2025-01-01".to_string(),
            recurrence: Some(Recurrence::Yearly),
        };
        save_category_target(&conn, &target1).unwrap();
        save_category_target(&conn, &target2).unwrap();
        let targets = load_category_targets(&conn).unwrap();
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].target_amount, dec!(6000));
        assert_eq!(targets[0].saved_amount, dec!(2000));
        assert_eq!(targets[0].recurrence, Some(Recurrence::Yearly));
    }

    #[test]
    fn test_delete_category_target() {
        let conn = setup_test_db();
        let target = CategoryTarget {
            id: "target-vacation".to_string(),
            category_name: "Vacation".to_string(),
            target_amount: dec!(5000),
            target_date: "2025-12".to_string(),
            saved_amount: dec!(0),
            created_at: "2025-01-01".to_string(),
            recurrence: None,
        };
        save_category_target(&conn, &target).unwrap();
        delete_category_target(&conn, "target-vacation").unwrap();
        let targets = load_category_targets(&conn).unwrap();
        assert!(targets.is_empty());
    }

    #[test]
    fn test_delete_category_target_nonexistent() {
        let conn = setup_test_db();
        let result = delete_category_target(&conn, "nonexistent");
        assert!(result.is_ok());
    }

    #[test]
    fn test_load_category_targets_ordered_by_date() {
        let conn = setup_test_db();
        let target1 = CategoryTarget {
            id: "t1".to_string(),
            category_name: "Later".to_string(),
            target_amount: dec!(1000),
            target_date: "2025-12".to_string(),
            saved_amount: dec!(0),
            created_at: "2025-01-01".to_string(),
            recurrence: None,
        };
        let target2 = CategoryTarget {
            id: "t2".to_string(),
            category_name: "Sooner".to_string(),
            target_amount: dec!(500),
            target_date: "2025-06".to_string(),
            saved_amount: dec!(0),
            created_at: "2025-01-01".to_string(),
            recurrence: None,
        };
        save_category_target(&conn, &target1).unwrap();
        save_category_target(&conn, &target2).unwrap();
        let targets = load_category_targets(&conn).unwrap();
        assert_eq!(targets[0].id, "t2"); // Sooner first
        assert_eq!(targets[1].id, "t1");
    }
}
