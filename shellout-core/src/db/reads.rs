use super::*;
use rusqlite::OptionalExtension;

// ---------------------------------------------------------------------------
// Query functions
// ---------------------------------------------------------------------------

fn load_strings(conn: &Connection, sql: &str) -> Result<Vec<String>, DbError> {
    let mut stmt = conn.prepare(sql).map_err(query_err)?;
    stmt.query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)
}

/// Loads all transactions, excluding those from archived accounts.
pub fn load_transactions(
    conn: &Connection,
    archived_accounts: &[String],
) -> Result<Vec<Transaction>, DbError> {
    let sql = if archived_accounts.is_empty() {
        format!("SELECT {TX_COLUMNS} FROM transactions ORDER BY date DESC, id DESC")
    } else {
        let placeholders: String = std::iter::repeat_n("?", archived_accounts.len())
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "SELECT {TX_COLUMNS} FROM transactions \
             WHERE account_name NOT IN ({placeholders}) \
             ORDER BY date DESC, id DESC"
        )
    };

    let mut stmt = conn.prepare(&sql).map_err(query_err)?;

    let params: Vec<&dyn rusqlite::types::ToSql> = archived_accounts
        .iter()
        .map(|s| s as &dyn rusqlite::types::ToSql)
        .collect();

    let rows = stmt
        .query_map(params.as_slice(), row_to_transaction)
        .map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Loads all transactions without any archive filtering.
pub fn load_all_transactions(conn: &Connection) -> Result<Vec<Transaction>, DbError> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {TX_COLUMNS} FROM transactions ORDER BY date DESC, id DESC"
        ))
        .map_err(query_err)?;

    let rows = stmt.query_map([], row_to_transaction).map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Loads a single transaction by its ID, or `None` if not found.
pub fn load_transaction_by_id(conn: &Connection, id: &str) -> Result<Option<Transaction>, DbError> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {TX_COLUMNS} FROM transactions WHERE id = ?1"
        ))
        .map_err(query_err)?;

    stmt.query_row([id], row_to_transaction)
        .optional()
        .map_err(query_err)
}

/// Loads all distinct categories from transactions and category_order.
pub fn load_categories(conn: &Connection) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT category FROM (
                SELECT category_name AS category FROM transactions WHERE category_name != ''
                UNION
                SELECT user_category AS category FROM transactions WHERE user_category IS NOT NULL AND user_category != ''
                UNION
                SELECT category_name AS category FROM category_order WHERE category_name NOT LIKE '=%'
            ) ORDER BY category",
        )
        .map_err(query_err)?;
    let categories = stmt
        .query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(query_err)?;
    Ok(categories)
}

/// Loads all distinct payee descriptions.
pub fn load_payees(conn: &Connection) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT description FROM transactions WHERE description != '' ORDER BY description",
        )
        .map_err(query_err)?;
    let payees = stmt
        .query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(query_err)?;
    Ok(payees)
}

/// Loads budget allowances for all months.
pub fn load_all_budgets(
    conn: &Connection,
) -> Result<HashMap<String, HashMap<String, Decimal>>, DbError> {
    let mut stmt = conn
        .prepare("SELECT month, category_name, amount FROM budget_allowances")
        .map_err(query_err)?;
    let mut result: HashMap<String, HashMap<String, Decimal>> = HashMap::new();
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                decimal_from_db(row.get(2)?),
            ))
        })
        .map_err(query_err)?;
    for row in rows {
        let (month, category, amount) = row.map_err(query_err)?;
        result.entry(month).or_default().insert(category, amount);
    }
    Ok(result)
}

/// Loads all scheduled transactions ordered by next date.
pub fn load_scheduled_transactions(
    conn: &Connection,
) -> Result<Vec<ScheduledTransaction>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, description, category, amount, currency, recurrence, next_date, created_at \
             FROM scheduled_transactions ORDER BY next_date ASC",
        )
        .map_err(query_err)?;

    let rows = stmt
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
        })
        .map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Loads all category targets ordered by target date.
pub fn load_category_targets(conn: &Connection) -> Result<Vec<CategoryTarget>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, category_name, target_amount, target_date, saved_amount, created_at, recurrence \
             FROM category_targets ORDER BY target_date ASC",
        )
        .map_err(query_err)?;

    let rows = stmt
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
        })
        .map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Loads the category display order.
pub fn load_category_order(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_strings(
        conn,
        "SELECT category_name FROM category_order ORDER BY position",
    )
}

/// Loads the account display order.
pub fn load_account_order(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_strings(
        conn,
        "SELECT account_name FROM account_order ORDER BY position",
    )
}

/// Loads hidden category names.
pub fn load_hidden_categories(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_strings(conn, "SELECT category_name FROM hidden_categories")
}

/// Loads ignored category names.
pub fn load_ignored_categories(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_strings(conn, "SELECT category_name FROM ignored_categories")
}

/// Loads inflow category names.
pub fn load_inflow_categories(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_strings(conn, "SELECT category_name FROM inflow_categories")
}

/// Loads the budget start date setting.
pub fn load_budget_start_date(conn: &Connection) -> Result<Option<String>, DbError> {
    conn.query_row(
        "SELECT text_value FROM settings WHERE key = 'budget_start_date'",
        [],
        |row| row.get::<_, Option<String>>(0),
    )
    .optional()
    .map(Option::flatten)
    .map_err(query_err)
}

/// Loads archived account names.
pub fn load_archived_accounts(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_strings(conn, "SELECT account_name FROM archived_accounts")
}

/// Loads accounts (those with transactions) and their current balance.
///
/// Balances come from the `account_balances` table, populated from the bank
/// source (Synci) at sync time. Accounts with transactions but no balance row
/// yet default to a zero balance.
pub fn load_accounts(conn: &Connection) -> Result<Vec<Account>, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT t.account_name, COALESCE(ab.balance, 0.0), COALESCE(ab.currency, 'DKK')
             FROM transactions t
             LEFT JOIN account_balances ab ON t.account_name = ab.account_name
             GROUP BY t.account_name
             ORDER BY t.account_name",
        )
        .map_err(query_err)?;

    let rows = stmt
        .query_map([], |row| {
            Ok(Account {
                name: row.get(0)?,
                balance: decimal_from_db(row.get(1)?),
                currency: row.get(2)?,
            })
        })
        .map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Finds candidate transactions that could match a scheduled transaction.
///
/// Filters by amount tolerance (10%, min 1.0) and excludes already-matched
/// and archived-account transactions. Results sorted by date proximity.
pub fn get_candidate_transactions(
    conn: &Connection,
    schedule: &ScheduledTransaction,
) -> Result<Vec<Transaction>, DbError> {
    let amount_f64 = decimal_to_db(schedule.amount);
    let amount_tolerance = (amount_f64.abs() * 0.1).max(1.0);
    let min_amount = amount_f64 - amount_tolerance;
    let max_amount = amount_f64 + amount_tolerance;

    let mut stmt = conn
        .prepare(
            "SELECT t.id, t.account_name, t.date, t.description, t.category_name, t.user_category, \
                    t.amount, t.currency, t.cleared, t.next_month, t.notes
             FROM transactions t
             LEFT JOIN schedule_matches sm ON t.id = sm.transaction_id AND sm.schedule_id = ?1
             LEFT JOIN archived_accounts aa ON t.account_name = aa.account_name
             WHERE sm.transaction_id IS NULL
               AND aa.account_name IS NULL
               AND t.amount BETWEEN ?2 AND ?3
             ORDER BY ABS(julianday(t.date) - julianday(?4)) ASC
             LIMIT 50",
        )
        .map_err(query_err)?;

    let rows = stmt
        .query_map(
            rusqlite::params![schedule.id, min_amount, max_amount, schedule.next_date],
            row_to_transaction,
        )
        .map_err(query_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(query_err)
}

/// Loads IDs of transactions already matched to schedules.
pub fn load_matched_transaction_ids(conn: &Connection) -> Result<HashSet<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT transaction_id FROM schedule_matches")
        .map_err(query_err)?;
    let ids = stmt
        .query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<HashSet<String>, _>>()
        .map_err(query_err)?;
    Ok(ids)
}

/// Loads IDs of ignored recurring transaction suggestions.
pub fn load_ignored_recurring_suggestions(conn: &Connection) -> Result<HashSet<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT suggestion_id FROM ignored_recurring_suggestions")
        .map_err(query_err)?;
    let ids = stmt
        .query_map([], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<HashSet<String>, _>>()
        .map_err(query_err)?;
    Ok(ids)
}

/// Loads the buffer target value from settings.
pub fn load_buffer_target(conn: &Connection) -> Result<Option<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT text_value FROM settings WHERE key = 'buffer_target'")
        .map_err(query_err)?;
    let result = stmt.query_row([], |row| row.get::<_, Option<String>>(0));
    match result {
        Ok(value) => Ok(value),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(query_err(e)),
    }
}

/// Loads folded headers from the database.
pub fn load_folded_headers(conn: &Connection) -> Result<Vec<String>, DbError> {
    load_strings(conn, "SELECT header_name FROM folded_headers")
}
