use color_eyre::Result;
use rusqlite::{Connection, params};

use crate::models::{Recurrence, ScheduledTransaction, Transaction};

use super::helpers::{decimal_from_db, decimal_to_db, row_to_transaction};

pub fn load_scheduled_transactions(conn: &Connection) -> Result<Vec<ScheduledTransaction>> {
    let mut stmt = conn.prepare(
        "SELECT id, description, category, amount, currency, recurrence, next_date, created_at
         FROM scheduled_transactions ORDER BY next_date ASC",
    )?;

    let schedules = stmt
        .query_map([], |row| {
            let recurrence_str: String = row.get(5)?;
            let recurrence =
                Recurrence::from_db_string(&recurrence_str).unwrap_or(Recurrence::Once);
            Ok(ScheduledTransaction {
                id: row.get(0)?,
                description: row.get(1)?,
                category: row.get(2)?,
                amount: decimal_from_db(row.get(3)?),
                currency: row.get(4)?,
                recurrence,
                next_date: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(schedules)
}

pub fn save_scheduled_transaction(
    conn: &Connection,
    schedule: &ScheduledTransaction,
) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO scheduled_transactions
         (id, description, category, amount, currency, recurrence, next_date, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            schedule.id,
            schedule.description,
            schedule.category,
            decimal_to_db(schedule.amount),
            schedule.currency,
            schedule.recurrence.to_db_string(),
            schedule.next_date,
            schedule.created_at
        ],
    )?;
    Ok(())
}

pub fn delete_scheduled_transaction(conn: &Connection, id: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM scheduled_transactions WHERE id = ?1",
        params![id],
    )?;
    Ok(())
}

pub fn rename_schedule_payee(
    conn: &Connection,
    old_payee: &str,
    new_payee: &str,
) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT id FROM scheduled_transactions WHERE description = ?1")?;
    let ids: Vec<String> = stmt
        .query_map(params![old_payee], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    conn.execute(
        "UPDATE scheduled_transactions SET description = ?1 WHERE description = ?2",
        params![new_payee, old_payee],
    )?;

    Ok(ids)
}

pub fn update_schedule_next_date(conn: &Connection, id: &str, next_date: &str) -> Result<()> {
    conn.execute(
        "UPDATE scheduled_transactions SET next_date = ?1 WHERE id = ?2",
        params![next_date, id],
    )?;
    Ok(())
}

pub fn save_schedule_match(
    conn: &Connection,
    schedule_id: &str,
    transaction_id: &str,
) -> Result<()> {
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT OR IGNORE INTO schedule_matches (schedule_id, transaction_id, matched_at)
         VALUES (?1, ?2, ?3)",
        params![schedule_id, transaction_id, now],
    )?;
    Ok(())
}

pub fn get_candidate_transactions(
    conn: &Connection,
    schedule: &ScheduledTransaction,
) -> Result<Vec<Transaction>> {
    let amount_f64 = decimal_to_db(schedule.amount);
    let amount_tolerance = (amount_f64.abs() * 0.1).max(1.0);
    let min_amount = amount_f64 - amount_tolerance;
    let max_amount = amount_f64 + amount_tolerance;

    let mut stmt = conn.prepare(
        "SELECT t.id, t.account_name, t.date, t.description, t.category_name, t.user_category, t.amount, t.balance, t.currency, t.cleared, t.next_month
         FROM transactions t
         LEFT JOIN schedule_matches sm ON t.id = sm.transaction_id AND sm.schedule_id = ?1
         LEFT JOIN archived_accounts aa ON t.account_name = aa.account_name
         WHERE sm.transaction_id IS NULL
           AND aa.account_name IS NULL
           AND t.amount BETWEEN ?2 AND ?3
         ORDER BY ABS(julianday(t.date) - julianday(?4)) ASC
         LIMIT 50"
    )?;

    let transactions = stmt
        .query_map(
            params![schedule.id, min_amount, max_amount, schedule.next_date],
            row_to_transaction,
        )?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(transactions)
}

pub fn load_matched_transaction_ids(
    conn: &Connection,
) -> Result<std::collections::HashSet<String>> {
    let mut stmt = conn.prepare("SELECT transaction_id FROM schedule_matches")?;
    let ids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<std::collections::HashSet<String>, _>>()?;
    Ok(ids)
}

pub fn load_ignored_recurring_suggestions(
    conn: &Connection,
) -> Result<std::collections::HashSet<String>> {
    let mut stmt = conn.prepare("SELECT suggestion_id FROM ignored_recurring_suggestions")?;
    let ids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<std::collections::HashSet<String>, _>>()?;
    Ok(ids)
}

pub fn ignore_recurring_suggestion(conn: &Connection, suggestion_id: &str) -> Result<()> {
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT OR IGNORE INTO ignored_recurring_suggestions (suggestion_id, ignored_at) VALUES (?1, ?2)",
        params![suggestion_id, now],
    )?;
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

    fn insert_test_transaction(conn: &Connection, id: &str, amount: f64, date: &str) {
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month)
             VALUES (?1, 'Test', ?2, 'Payee', 'Category', ?3, 0, 'USD', 0, 0)",
            params![id, date, amount],
        ).unwrap();
    }

    // Scheduled transactions tests
    #[test]
    fn test_load_scheduled_transactions_empty() {
        let conn = setup_test_db();
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert!(schedules.is_empty());
    }

    #[test]
    fn test_save_and_load_scheduled_transaction() {
        let conn = setup_test_db();
        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        save_scheduled_transaction(&conn, &schedule).unwrap();
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert_eq!(schedules.len(), 1);
        assert_eq!(schedules[0].id, "sched-1");
        assert_eq!(schedules[0].description, "Netflix");
        assert_eq!(schedules[0].category, "Entertainment");
        assert_eq!(schedules[0].amount, dec!(-15.99));
        assert_eq!(schedules[0].recurrence, Recurrence::Monthly(15));
    }

    #[test]
    fn test_save_scheduled_transaction_replaces_existing() {
        let conn = setup_test_db();
        let schedule1 = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let schedule2 = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix Premium".to_string(),
            category: "Streaming".to_string(),
            amount: dec!(-22.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(1),
            next_date: "2025-03-01".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        save_scheduled_transaction(&conn, &schedule1).unwrap();
        save_scheduled_transaction(&conn, &schedule2).unwrap();
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert_eq!(schedules.len(), 1);
        assert_eq!(schedules[0].description, "Netflix Premium");
        assert_eq!(schedules[0].amount, dec!(-22.99));
    }

    #[test]
    fn test_load_scheduled_transactions_ordered_by_date() {
        let conn = setup_test_db();
        let later = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Later".to_string(),
            category: "Cat".to_string(),
            amount: dec!(-10),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(1),
            next_date: "2025-12-01".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let sooner = ScheduledTransaction {
            id: "sched-2".to_string(),
            description: "Sooner".to_string(),
            category: "Cat".to_string(),
            amount: dec!(-10),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(1),
            next_date: "2025-02-01".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        save_scheduled_transaction(&conn, &later).unwrap();
        save_scheduled_transaction(&conn, &sooner).unwrap();
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert_eq!(schedules[0].id, "sched-2"); // Sooner first
        assert_eq!(schedules[1].id, "sched-1");
    }

    #[test]
    fn test_delete_scheduled_transaction() {
        let conn = setup_test_db();
        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        save_scheduled_transaction(&conn, &schedule).unwrap();
        delete_scheduled_transaction(&conn, "sched-1").unwrap();
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert!(schedules.is_empty());
    }

    #[test]
    fn test_delete_scheduled_transaction_nonexistent() {
        let conn = setup_test_db();
        let result = delete_scheduled_transaction(&conn, "nonexistent");
        assert!(result.is_ok());
    }

    // Rename payee tests
    #[test]
    fn test_rename_schedule_payee() {
        let conn = setup_test_db();
        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        save_scheduled_transaction(&conn, &schedule).unwrap();
        let affected = rename_schedule_payee(&conn, "Netflix", "Netflix Subscription").unwrap();
        assert_eq!(affected, vec!["sched-1"]);
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert_eq!(schedules[0].description, "Netflix Subscription");
    }

    #[test]
    fn test_rename_schedule_payee_multiple() {
        let conn = setup_test_db();
        for i in 1..=3 {
            let schedule = ScheduledTransaction {
                id: format!("sched-{}", i),
                description: "Netflix".to_string(),
                category: "Entertainment".to_string(),
                amount: dec!(-15.99),
                currency: "USD".to_string(),
                recurrence: Recurrence::Monthly(i as u8),
                next_date: format!("2025-02-{:02}", i),
                created_at: "2025-01-01".to_string(),
            };
            save_scheduled_transaction(&conn, &schedule).unwrap();
        }
        let affected = rename_schedule_payee(&conn, "Netflix", "Netflix Sub").unwrap();
        assert_eq!(affected.len(), 3);
    }

    #[test]
    fn test_rename_schedule_payee_no_match() {
        let conn = setup_test_db();
        let affected = rename_schedule_payee(&conn, "Netflix", "Something").unwrap();
        assert!(affected.is_empty());
    }

    // Update next date tests
    #[test]
    fn test_update_schedule_next_date() {
        let conn = setup_test_db();
        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        save_scheduled_transaction(&conn, &schedule).unwrap();
        update_schedule_next_date(&conn, "sched-1", "2025-03-15").unwrap();
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert_eq!(schedules[0].next_date, "2025-03-15");
    }

    // Schedule matches tests
    #[test]
    fn test_save_and_load_schedule_match() {
        let conn = setup_test_db();
        save_schedule_match(&conn, "sched-1", "trans-1").unwrap();
        save_schedule_match(&conn, "sched-1", "trans-2").unwrap();
        let matched = load_matched_transaction_ids(&conn).unwrap();
        assert_eq!(matched.len(), 2);
        assert!(matched.contains("trans-1"));
        assert!(matched.contains("trans-2"));
    }

    #[test]
    fn test_save_schedule_match_idempotent() {
        let conn = setup_test_db();
        save_schedule_match(&conn, "sched-1", "trans-1").unwrap();
        save_schedule_match(&conn, "sched-1", "trans-1").unwrap();
        let matched = load_matched_transaction_ids(&conn).unwrap();
        assert_eq!(matched.len(), 1);
    }

    #[test]
    fn test_load_matched_transaction_ids_empty() {
        let conn = setup_test_db();
        let matched = load_matched_transaction_ids(&conn).unwrap();
        assert!(matched.is_empty());
    }

    // Ignored recurring suggestions tests
    #[test]
    fn test_load_ignored_recurring_suggestions_empty() {
        let conn = setup_test_db();
        let ignored = load_ignored_recurring_suggestions(&conn).unwrap();
        assert!(ignored.is_empty());
    }

    #[test]
    fn test_ignore_and_load_recurring_suggestions() {
        let conn = setup_test_db();
        ignore_recurring_suggestion(&conn, "suggestion-1").unwrap();
        ignore_recurring_suggestion(&conn, "suggestion-2").unwrap();
        let ignored = load_ignored_recurring_suggestions(&conn).unwrap();
        assert_eq!(ignored.len(), 2);
        assert!(ignored.contains("suggestion-1"));
        assert!(ignored.contains("suggestion-2"));
    }

    #[test]
    fn test_ignore_recurring_suggestion_idempotent() {
        let conn = setup_test_db();
        ignore_recurring_suggestion(&conn, "suggestion-1").unwrap();
        ignore_recurring_suggestion(&conn, "suggestion-1").unwrap();
        let ignored = load_ignored_recurring_suggestions(&conn).unwrap();
        assert_eq!(ignored.len(), 1);
    }

    // Candidate transactions tests
    #[test]
    fn test_get_candidate_transactions_empty() {
        let conn = setup_test_db();
        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
        assert!(candidates.is_empty());
    }

    #[test]
    fn test_get_candidate_transactions_by_amount() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", -15.99, "2025-02-15");
        insert_test_transaction(&conn, "t2", -100.00, "2025-02-15"); // Too different

        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].id, "t1");
    }

    #[test]
    fn test_get_candidate_transactions_excludes_matched() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", -15.99, "2025-02-15");
        insert_test_transaction(&conn, "t2", -15.99, "2025-02-14");
        save_schedule_match(&conn, "sched-1", "t1").unwrap();

        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].id, "t2");
    }

    #[test]
    fn test_get_candidate_transactions_excludes_archived_accounts() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO transactions (id, account_name, date, description, category_name, amount, balance, currency, cleared, next_month)
             VALUES ('t1', 'ArchivedAccount', '2025-02-15', 'Payee', 'Category', -15.99, 0, 'USD', 0, 0)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO archived_accounts (account_name) VALUES ('ArchivedAccount')",
            [],
        )
        .unwrap();

        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
        assert!(candidates.is_empty());
    }

    #[test]
    fn test_get_candidate_transactions_orders_by_date_proximity() {
        let conn = setup_test_db();
        insert_test_transaction(&conn, "t1", -15.99, "2025-02-20"); // 5 days away
        insert_test_transaction(&conn, "t2", -15.99, "2025-02-14"); // 1 day away
        insert_test_transaction(&conn, "t3", -15.99, "2025-02-10"); // 5 days away

        let schedule = ScheduledTransaction {
            id: "sched-1".to_string(),
            description: "Netflix".to_string(),
            category: "Entertainment".to_string(),
            amount: dec!(-15.99),
            currency: "USD".to_string(),
            recurrence: Recurrence::Monthly(15),
            next_date: "2025-02-15".to_string(),
            created_at: "2025-01-01".to_string(),
        };
        let candidates = get_candidate_transactions(&conn, &schedule).unwrap();
        assert_eq!(candidates.len(), 3);
        assert_eq!(candidates[0].id, "t2"); // Closest to scheduled date
    }

    // Recurrence parsing tests
    #[test]
    fn test_load_schedule_with_once_recurrence() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO scheduled_transactions (id, description, category, amount, currency, recurrence, next_date, created_at)
             VALUES ('s1', 'One-time', 'Cat', -100, 'USD', 'once', '2025-02-01', '2025-01-01')",
            [],
        ).unwrap();
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert_eq!(schedules[0].recurrence, Recurrence::Once);
    }

    #[test]
    fn test_load_schedule_with_invalid_recurrence_defaults_to_once() {
        let conn = setup_test_db();
        conn.execute(
            "INSERT INTO scheduled_transactions (id, description, category, amount, currency, recurrence, next_date, created_at)
             VALUES ('s1', 'Invalid', 'Cat', -100, 'USD', 'invalid_recurrence', '2025-02-01', '2025-01-01')",
            [],
        ).unwrap();
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert_eq!(schedules[0].recurrence, Recurrence::Once);
    }

    #[test]
    fn test_save_schedule_with_various_recurrences() {
        let conn = setup_test_db();
        let recurrences = [
            Recurrence::Weekly,
            Recurrence::Biweekly,
            Recurrence::MonthlyLast,
            Recurrence::Bimonthly,
            Recurrence::Quarterly,
            Recurrence::Semiannual,
            Recurrence::Yearly,
        ];
        for (i, recurrence) in recurrences.iter().enumerate() {
            let schedule = ScheduledTransaction {
                id: format!("sched-{}", i),
                description: "Test".to_string(),
                category: "Cat".to_string(),
                amount: dec!(-10),
                currency: "USD".to_string(),
                recurrence: *recurrence,
                next_date: "2025-02-01".to_string(),
                created_at: "2025-01-01".to_string(),
            };
            save_scheduled_transaction(&conn, &schedule).unwrap();
        }
        let schedules = load_scheduled_transactions(&conn).unwrap();
        assert_eq!(schedules.len(), 7);
        for (i, recurrence) in recurrences.iter().enumerate() {
            assert_eq!(schedules[i].recurrence, *recurrence);
        }
    }
}
