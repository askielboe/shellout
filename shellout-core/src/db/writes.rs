use super::*;

/// Imports transactions from a JSON string into the database.
///
/// Returns `(imported, skipped)` counts. Existing transactions (by ID) are skipped.
/// The caller is responsible for reading the file and stripping BOM if needed.
pub fn import_transactions(
    conn: &Connection,
    json_content: &str,
) -> Result<(usize, usize), DbError> {
    use crate::models::JsonTransaction;
    use rusqlite::params;

    let json_transactions: Vec<JsonTransaction> =
        serde_json::from_str(json_content).map_err(|e| DbError::QueryFailed {
            message: format!("Failed to parse JSON: {}", e),
        })?;

    let mut imported = 0;
    let mut skipped = 0;

    for jt in json_transactions {
        let t = jt.into_transaction();
        let amount_f64 = decimal_to_db(t.amount);
        let result = conn
            .execute(
                "INSERT OR IGNORE INTO transactions (id, account_name, date, description, category_name, amount, currency)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    t.id,
                    t.account_name,
                    t.date,
                    t.description,
                    t.category_name,
                    amount_f64,
                    t.currency
                ],
            )
            .map_err(query_err)?;
        if result > 0 {
            imported += 1;
        } else {
            skipped += 1;
        }
    }

    Ok((imported, skipped))
}

// ---------------------------------------------------------------------------
// Budget write operations
// ---------------------------------------------------------------------------

/// Saves a budget allowance for a category and month.
pub fn save_budget(
    conn: &Connection,
    category: &str,
    month: &str,
    amount: Decimal,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR REPLACE INTO budget_allowances (category_name, month, amount) VALUES (?1, ?2, ?3)",
        rusqlite::params![category, month, decimal_to_db(amount)],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Deletes a budget allowance for a category and month.
pub fn delete_budget(conn: &Connection, category: &str, month: &str) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM budget_allowances WHERE category_name = ?1 AND month = ?2",
        rusqlite::params![category, month],
    )
    .map_err(query_err)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Transaction write operations
// ---------------------------------------------------------------------------

/// Generates SQL placeholders for IN clauses (e.g., "?, ?, ?").
fn make_placeholders(count: usize) -> String {
    std::iter::repeat_n("?", count)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Updates the user-assigned category for a single transaction.
pub fn update_user_category(
    conn: &Connection,
    transaction_id: &str,
    category: &str,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE transactions SET user_category = ?1 WHERE id = ?2",
        rusqlite::params![category, transaction_id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Updates the user-assigned category for multiple transactions at once.
pub fn update_user_category_bulk(
    conn: &Connection,
    ids: &[&str],
    category: &str,
) -> Result<(), DbError> {
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "UPDATE transactions SET user_category = ?1 WHERE id IN ({})",
        make_placeholders(ids.len())
    );
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![&category];
    params.extend(ids.iter().map(|id| id as &dyn rusqlite::ToSql));
    conn.execute(&sql, rusqlite::params_from_iter(params))
        .map_err(query_err)?;
    Ok(())
}

/// Sets the cleared flag on a single transaction.
pub fn set_transaction_cleared(
    conn: &Connection,
    transaction_id: &str,
    cleared: bool,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE transactions SET cleared = ?1 WHERE id = ?2",
        rusqlite::params![cleared as i32, transaction_id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Sets the cleared flag on multiple transactions at once.
pub fn set_transactions_cleared_bulk(
    conn: &Connection,
    ids: &[&str],
    cleared: bool,
) -> Result<(), DbError> {
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "UPDATE transactions SET cleared = ?1 WHERE id IN ({})",
        make_placeholders(ids.len())
    );
    let cleared_val = cleared as i32;
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![&cleared_val];
    params.extend(ids.iter().map(|id| id as &dyn rusqlite::ToSql));
    conn.execute(&sql, rusqlite::params_from_iter(params))
        .map_err(query_err)?;
    Ok(())
}

/// Sets the next_month flag on a single transaction.
pub fn set_transaction_next_month(
    conn: &Connection,
    transaction_id: &str,
    next_month: bool,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE transactions SET next_month = ?1 WHERE id = ?2",
        rusqlite::params![next_month as i32, transaction_id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Sets the next_month flag on multiple transactions at once.
pub fn set_transactions_next_month_bulk(
    conn: &Connection,
    ids: &[&str],
    next_month: bool,
) -> Result<(), DbError> {
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "UPDATE transactions SET next_month = ?1 WHERE id IN ({})",
        make_placeholders(ids.len())
    );
    let next_month_val = next_month as i32;
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![&next_month_val];
    params.extend(ids.iter().map(|id| id as &dyn rusqlite::ToSql));
    conn.execute(&sql, rusqlite::params_from_iter(params))
        .map_err(query_err)?;
    Ok(())
}

/// Sanitizes note text by stripping control characters (except newline),
/// trimming whitespace, and truncating to 500 characters.
///
/// Returns `None` if the result is empty after sanitization.
pub fn sanitize_notes(input: &str) -> Option<String> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    let truncated: String = trimmed.chars().take(500).collect();
    Some(truncated)
}

/// Sets the notes on a single transaction.
///
/// Pass `None` to clear the notes. Input is sanitized before writing.
pub fn set_transaction_notes(
    conn: &Connection,
    transaction_id: &str,
    notes: Option<&str>,
) -> Result<(), DbError> {
    let sanitized = notes.and_then(sanitize_notes);
    conn.execute(
        "UPDATE transactions SET notes = ?1 WHERE id = ?2",
        rusqlite::params![sanitized, transaction_id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Renames a payee (description) across all matching transactions.
/// Returns the IDs of affected transactions.
pub fn rename_payee(
    conn: &Connection,
    old_payee: &str,
    new_payee: &str,
) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT id FROM transactions WHERE description = ?1")
        .map_err(query_err)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![old_payee], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)?;

    conn.execute(
        "UPDATE transactions SET description = ?1 WHERE description = ?2",
        rusqlite::params![new_payee, old_payee],
    )
    .map_err(query_err)?;

    Ok(ids)
}

/// Unassigns a category from all transactions that have it.
/// Returns the IDs of affected transactions.
pub fn unassign_category(conn: &Connection, category: &str) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT id FROM transactions WHERE user_category = ?1")
        .map_err(query_err)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![category], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)?;

    conn.execute(
        "UPDATE transactions SET user_category = NULL WHERE user_category = ?1",
        rusqlite::params![category],
    )
    .map_err(query_err)?;

    Ok(ids)
}

/// Reassigns transactions from one category to another.
/// Returns the IDs of affected transactions.
pub fn reassign_category(
    conn: &Connection,
    old_category: &str,
    new_category: &str,
) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT id FROM transactions WHERE user_category = ?1")
        .map_err(query_err)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![old_category], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)?;

    conn.execute(
        "UPDATE transactions SET user_category = ?1 WHERE user_category = ?2",
        rusqlite::params![new_category, old_category],
    )
    .map_err(query_err)?;

    Ok(ids)
}

// ---------------------------------------------------------------------------
// Schedule write operations
// ---------------------------------------------------------------------------

/// Saves or replaces a scheduled transaction.
pub fn save_scheduled_transaction(
    conn: &Connection,
    schedule: &ScheduledTransaction,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR REPLACE INTO scheduled_transactions
         (id, description, category, amount, currency, recurrence, next_date, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![
            schedule.id,
            schedule.description,
            schedule.category,
            decimal_to_db(schedule.amount),
            schedule.currency,
            schedule.recurrence.to_db_string(),
            schedule.next_date,
            schedule.created_at
        ],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Deletes a scheduled transaction by ID.
pub fn delete_scheduled_transaction(conn: &Connection, id: &str) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM scheduled_transactions WHERE id = ?1",
        rusqlite::params![id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Renames a payee across all scheduled transactions.
/// Returns the IDs of affected schedules.
pub fn rename_schedule_payee(
    conn: &Connection,
    old_payee: &str,
    new_payee: &str,
) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT id FROM scheduled_transactions WHERE description = ?1")
        .map_err(query_err)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![old_payee], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)?;

    conn.execute(
        "UPDATE scheduled_transactions SET description = ?1 WHERE description = ?2",
        rusqlite::params![new_payee, old_payee],
    )
    .map_err(query_err)?;

    Ok(ids)
}

/// Updates the next occurrence date for a scheduled transaction.
pub fn update_schedule_next_date(
    conn: &Connection,
    id: &str,
    next_date: &str,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE scheduled_transactions SET next_date = ?1 WHERE id = ?2",
        rusqlite::params![next_date, id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Links a transaction to a schedule as a match.
pub fn save_schedule_match(
    conn: &Connection,
    schedule_id: &str,
    transaction_id: &str,
) -> Result<(), DbError> {
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT OR IGNORE INTO schedule_matches (schedule_id, transaction_id, matched_at)
         VALUES (?1, ?2, ?3)",
        rusqlite::params![schedule_id, transaction_id, now],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Marks a recurring suggestion as ignored.
pub fn ignore_recurring_suggestion(conn: &Connection, suggestion_id: &str) -> Result<(), DbError> {
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT OR IGNORE INTO ignored_recurring_suggestions (suggestion_id, ignored_at) VALUES (?1, ?2)",
        rusqlite::params![suggestion_id, now],
    )
    .map_err(query_err)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Target CRUD + category metadata writes
// ---------------------------------------------------------------------------

/// Saves or replaces a category target.
pub fn save_category_target(conn: &Connection, target: &CategoryTarget) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR REPLACE INTO category_targets
         (id, category_name, target_amount, target_date, saved_amount, created_at, recurrence)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            target.id,
            target.category_name,
            decimal_to_db(target.target_amount),
            target.target_date,
            decimal_to_db(target.saved_amount),
            target.created_at,
            target.recurrence.map(|r| r.to_db_string())
        ],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Deletes a category target by ID.
pub fn delete_category_target(conn: &Connection, id: &str) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM category_targets WHERE id = ?1",
        rusqlite::params![id],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Adds a value to a single-column set table (INSERT OR IGNORE).
pub fn add_to_string_set(
    conn: &Connection,
    table: &str,
    column: &str,
    value: &str,
) -> Result<(), DbError> {
    let sql = format!("INSERT OR IGNORE INTO {} ({}) VALUES (?1)", table, column);
    conn.execute(&sql, rusqlite::params![value])
        .map_err(query_err)?;
    Ok(())
}

/// Removes a value from a single-column set table.
pub fn remove_from_string_set(
    conn: &Connection,
    table: &str,
    column: &str,
    value: &str,
) -> Result<(), DbError> {
    let sql = format!("DELETE FROM {} WHERE {} = ?1", table, column);
    conn.execute(&sql, rusqlite::params![value])
        .map_err(query_err)?;
    Ok(())
}

/// Persists an ordered list of items into a table with a position column.
pub fn save_order(
    conn: &Connection,
    table: &str,
    column: &str,
    items: &[String],
) -> Result<(), DbError> {
    conn.execute(&format!("DELETE FROM {}", table), [])
        .map_err(query_err)?;
    let sql = format!(
        "INSERT INTO {} ({}, position) VALUES (?1, ?2)",
        table, column
    );
    let mut stmt = conn.prepare(&sql).map_err(query_err)?;
    for (i, name) in items.iter().enumerate() {
        stmt.execute(rusqlite::params![name, i as i64])
            .map_err(query_err)?;
    }
    Ok(())
}

/// Adds a category to hidden_categories.
pub fn hide_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    add_to_string_set(conn, "hidden_categories", "category_name", name)
}

/// Removes a category from hidden_categories.
pub fn unhide_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    remove_from_string_set(conn, "hidden_categories", "category_name", name)
}

/// Adds a category to ignored_categories.
pub fn ignore_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    add_to_string_set(conn, "ignored_categories", "category_name", name)
}

/// Removes a category from ignored_categories.
pub fn unignore_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    remove_from_string_set(conn, "ignored_categories", "category_name", name)
}

/// Adds a category to inflow_categories.
pub fn add_inflow_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    add_to_string_set(conn, "inflow_categories", "category_name", name)
}

/// Removes a category from inflow_categories.
pub fn remove_inflow_category(conn: &Connection, name: &str) -> Result<(), DbError> {
    remove_from_string_set(conn, "inflow_categories", "category_name", name)
}

/// Persists the category ordering.
pub fn save_category_order(conn: &Connection, categories: &[String]) -> Result<(), DbError> {
    save_order(conn, "category_order", "category_name", categories)
}

/// Renames a category across all tables in the database.
/// Returns the IDs of affected transactions.
pub fn rename_category(
    conn: &Connection,
    old_name: &str,
    new_name: &str,
) -> Result<Vec<String>, DbError> {
    let mut stmt = conn
        .prepare("SELECT id FROM transactions WHERE user_category = ?1")
        .map_err(query_err)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![old_name], |row| row.get(0))
        .map_err(query_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_err)?;

    conn.execute(
        "UPDATE transactions SET user_category = ?1 WHERE user_category = ?2",
        rusqlite::params![new_name, old_name],
    )
    .map_err(query_err)?;

    // Tables that store the category under a `category_name` column. Names are
    // compile-time constants, so the formatted SQL carries no user input.
    for table in [
        "category_order",
        "budget_allowances",
        "hidden_categories",
        "ignored_categories",
        "inflow_categories",
    ] {
        conn.execute(
            &format!("UPDATE {table} SET category_name = ?1 WHERE category_name = ?2"),
            rusqlite::params![new_name, old_name],
        )
        .map_err(query_err)?;
    }

    conn.execute(
        "UPDATE category_targets SET category_name = ?1, id = ?3 WHERE category_name = ?2",
        rusqlite::params![new_name, old_name, format!("target-{}", new_name)],
    )
    .map_err(query_err)?;

    conn.execute(
        "UPDATE scheduled_transactions SET category = ?1 WHERE category = ?2",
        rusqlite::params![new_name, old_name],
    )
    .map_err(query_err)?;

    Ok(ids)
}

// ---------------------------------------------------------------------------
// Account writes + synced settings
// ---------------------------------------------------------------------------

/// Saves (upserts) the current balance for each account.
///
/// Account balances come from the bank source (Synci) at sync time and are the
/// authoritative anchor for net-worth calculations; transactions no longer carry
/// a per-row running balance.
pub fn save_account_balances(conn: &Connection, accounts: &[Account]) -> Result<(), DbError> {
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    for acc in accounts {
        conn.execute(
            "INSERT OR REPLACE INTO account_balances (account_name, balance, currency, updated_at)
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![acc.name, decimal_to_db(acc.balance), acc.currency, now],
        )
        .map_err(query_err)?;
    }
    Ok(())
}

/// Archives an account.
pub fn archive_account(conn: &Connection, account_name: &str) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR IGNORE INTO archived_accounts (account_name) VALUES (?1)",
        rusqlite::params![account_name],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Unarchives an account.
pub fn unarchive_account(conn: &Connection, account_name: &str) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM archived_accounts WHERE account_name = ?1",
        rusqlite::params![account_name],
    )
    .map_err(query_err)?;
    Ok(())
}

/// Persists the account ordering.
pub fn save_account_order(conn: &Connection, accounts: &[String]) -> Result<(), DbError> {
    save_order(conn, "account_order", "account_name", accounts)
}

/// Adds a header to the folded headers set.
pub fn fold_header(conn: &Connection, header: &str) -> Result<(), DbError> {
    add_to_string_set(conn, "folded_headers", "header_name", header)
}

/// Removes a header from the folded headers set.
pub fn unfold_header(conn: &Connection, header: &str) -> Result<(), DbError> {
    remove_from_string_set(conn, "folded_headers", "header_name", header)
}

/// Saves or clears the budget start date setting.
pub fn save_budget_start_date(conn: &Connection, date: Option<&str>) -> Result<(), DbError> {
    match date {
        Some(d) if !d.is_empty() => {
            conn.execute(
                "INSERT OR REPLACE INTO settings (key, value, text_value) VALUES ('budget_start_date', 0, ?1)",
                rusqlite::params![d],
            )
            .map_err(query_err)?;
        }
        _ => {
            conn.execute("DELETE FROM settings WHERE key = 'budget_start_date'", [])
                .map_err(query_err)?;
        }
    }
    Ok(())
}

/// Saves the buffer target value to settings.
pub fn save_buffer_target(conn: &Connection, value: Option<&str>) -> Result<(), DbError> {
    match value {
        Some(v) if !v.is_empty() => {
            conn.execute(
                "INSERT OR REPLACE INTO settings (key, value, text_value) VALUES ('buffer_target', 0, ?1)",
                rusqlite::params![v],
            )
            .map_err(query_err)?;
        }
        _ => {
            conn.execute("DELETE FROM settings WHERE key = 'buffer_target'", [])
                .map_err(query_err)?;
        }
    }
    Ok(())
}
