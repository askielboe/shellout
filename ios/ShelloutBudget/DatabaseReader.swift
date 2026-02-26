import Foundation
import SQLite3

/// Read-only SQLite database wrapper using the C API.
final class DatabaseReader {
    private var db: OpaquePointer?
    let url: URL

    init(url: URL) throws {
        self.url = url
        let rc = sqlite3_open_v2(url.path, &db, SQLITE_OPEN_READONLY | SQLITE_OPEN_NOMUTEX, nil)
        guard rc == SQLITE_OK else {
            let msg = db.flatMap { String(cString: sqlite3_errmsg($0)) } ?? "unknown error"
            throw DatabaseError.openFailed(msg)
        }
    }

    deinit {
        sqlite3_close(db)
    }

    /// Returns the last modification date of the database file.
    var lastModified: Date? {
        try? FileManager.default.attributesOfItem(atPath: url.path)[.modificationDate] as? Date
    }

    // MARK: - Queries

    /// Load all transactions, excluding archived accounts.
    func loadTransactions() throws -> [Transaction] {
        let sql = """
            SELECT t.id, t.account_name, t.date, t.description, t.category_name,
                   t.user_category, t.amount, t.balance, t.currency, t.cleared, t.next_month
            FROM transactions t
            LEFT JOIN archived_accounts aa ON t.account_name = aa.account_name
            WHERE aa.account_name IS NULL
            ORDER BY t.date DESC, t.id DESC
            """
        return try query(sql) { stmt in
            Transaction(
                id: string(stmt, 0),
                accountName: string(stmt, 1),
                date: string(stmt, 2),
                description: string(stmt, 3),
                categoryName: string(stmt, 4),
                userCategory: optionalString(stmt, 5),
                amount: decimal(stmt, 6),
                balance: decimal(stmt, 7),
                currency: string(stmt, 8),
                cleared: sqlite3_column_int(stmt, 9) != 0,
                nextMonth: sqlite3_column_int(stmt, 10) != 0
            )
        }
    }

    /// Load budget allowances for all months.
    func loadAllBudgets() throws -> [String: [String: Decimal]] {
        let sql = "SELECT month, category_name, amount FROM budget_allowances"
        var result: [String: [String: Decimal]] = [:]
        let rows: [(String, String, Decimal)] = try query(sql) { stmt in
            (string(stmt, 0), string(stmt, 1), decimal(stmt, 2))
        }
        for (month, category, amount) in rows {
            result[month, default: [:]][category] = amount
        }
        return result
    }

    /// Load scheduled transactions.
    func loadSchedules() throws -> [ScheduledTransaction] {
        let sql = """
            SELECT id, description, category, amount, currency, recurrence, next_date, created_at
            FROM scheduled_transactions ORDER BY next_date ASC
            """
        return try query(sql) { stmt in
            let recurrenceStr = string(stmt, 5)
            let recurrence = Recurrence.fromDBString(recurrenceStr) ?? .once
            return ScheduledTransaction(
                id: string(stmt, 0),
                description: string(stmt, 1),
                category: string(stmt, 2),
                amount: decimal(stmt, 3),
                currency: string(stmt, 4),
                recurrence: recurrence,
                nextDate: string(stmt, 6),
                createdAt: string(stmt, 7)
            )
        }
    }

    /// Load category targets.
    func loadCategoryTargets() throws -> [CategoryTarget] {
        let sql = """
            SELECT id, category_name, target_amount, target_date, saved_amount, created_at, recurrence
            FROM category_targets ORDER BY target_date ASC
            """
        return try query(sql) { stmt in
            let recurrenceStr = optionalString(stmt, 6)
            let recurrence = recurrenceStr.flatMap { Recurrence.fromDBString($0) }
            return CategoryTarget(
                id: string(stmt, 0),
                categoryName: string(stmt, 1),
                targetAmount: decimal(stmt, 2),
                targetDate: string(stmt, 3),
                savedAmount: decimal(stmt, 4),
                createdAt: string(stmt, 5),
                recurrence: recurrence
            )
        }
    }

    /// Load category order (headers prefixed with `=`).
    func loadCategoryOrder() throws -> [String] {
        let sql = "SELECT category_name FROM category_order ORDER BY position ASC"
        return try query(sql) { stmt in string(stmt, 0) }
    }

    /// Load hidden category names.
    func loadHiddenCategories() throws -> Set<String> {
        let sql = "SELECT category_name FROM hidden_categories"
        return Set(try query(sql) { stmt in string(stmt, 0) })
    }

    /// Load ignored category names.
    func loadIgnoredCategories() throws -> Set<String> {
        let sql = "SELECT category_name FROM ignored_categories"
        return Set(try query(sql) { stmt in string(stmt, 0) })
    }

    /// Load inflow category names.
    func loadInflowCategories() throws -> Set<String> {
        let sql = "SELECT category_name FROM inflow_categories"
        return Set(try query(sql) { stmt in string(stmt, 0) })
    }

    /// Load budget start date from settings.
    func loadBudgetStartDate() throws -> String? {
        let sql = "SELECT text_value FROM settings WHERE key = 'budget_start_date'"
        let rows: [String?] = try query(sql) { stmt in optionalString(stmt, 0) }
        return rows.first.flatMap { $0 }
    }

    /// Load archived account names.
    func loadArchivedAccounts() throws -> Set<String> {
        let sql = "SELECT account_name FROM archived_accounts"
        return Set(try query(sql) { stmt in string(stmt, 0) })
    }

    // MARK: - Private helpers

    private func query<T>(_ sql: String, map: (OpaquePointer) -> T) throws -> [T] {
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else {
            let msg = db.flatMap { String(cString: sqlite3_errmsg($0)) } ?? "unknown error"
            throw DatabaseError.queryFailed(msg)
        }
        defer { sqlite3_finalize(stmt) }

        var results: [T] = []
        while sqlite3_step(stmt) == SQLITE_ROW {
            results.append(map(stmt!))
        }
        return results
    }

    private func string(_ stmt: OpaquePointer?, _ col: Int32) -> String {
        if let cStr = sqlite3_column_text(stmt, col) {
            return String(cString: cStr)
        }
        return ""
    }

    private func optionalString(_ stmt: OpaquePointer?, _ col: Int32) -> String? {
        if sqlite3_column_type(stmt, col) == SQLITE_NULL { return nil }
        if let cStr = sqlite3_column_text(stmt, col) {
            return String(cString: cStr)
        }
        return nil
    }

    private func decimal(_ stmt: OpaquePointer?, _ col: Int32) -> Decimal {
        Decimal(sqlite3_column_double(stmt, col))
    }
}

enum DatabaseError: LocalizedError {
    case openFailed(String)
    case queryFailed(String)

    var errorDescription: String? {
        switch self {
        case .openFailed(let msg): return "Failed to open database: \(msg)"
        case .queryFailed(let msg): return "Query failed: \(msg)"
        }
    }
}
