import Foundation
import ShelloutCore

/// Thin adapter between local Swift types and shellout-core FFI types.
enum CoreBridge {

    /// Loads budget view data for a month by calling the shared Rust library.
    ///
    /// This replaces the old DatabaseReader + BudgetCalculator pipeline with a
    /// single FFI call that handles database access and calculation in Rust.
    static func loadBudgetData(dbPath: String, month: String) throws -> BudgetViewData {
        try loadBudgetViewData(dbPath: dbPath, month: month)
    }

    /// Converts FFI category sums to local Swift CategorySum values.
    static func convertCategorySums(_ ffiSums: [ShelloutCore.CategorySum]) -> [CategorySum] {
        ffiSums.map { ffi in
            CategorySum(
                category: ffi.category,
                rollover: Foundation.Decimal(string: ffi.rollover) ?? 0,
                inflow: Foundation.Decimal(string: ffi.inflow) ?? 0,
                outflow: Foundation.Decimal(string: ffi.outflow) ?? 0,
                budget: ffi.budget.flatMap { Foundation.Decimal(string: $0) },
                scheduledDue: Foundation.Decimal(string: ffi.scheduledDue) ?? 0,
                scheduledSavingsNeeded: Foundation.Decimal(string: ffi.scheduledSavingsNeeded) ?? 0,
                scheduledSavingsAccumulated: Foundation.Decimal(string: ffi.scheduledSavingsAccumulated) ?? 0,
                targetNeeded: Foundation.Decimal(string: ffi.targetNeeded) ?? 0,
                allCleared: ffi.allCleared,
                avg12mSpending: ffi.avg12mSpending.flatMap { Foundation.Decimal(string: $0) }
            )
        }
    }

    /// Converts FFI transactions to local Swift Transaction values.
    static func convertTransactions(_ ffiTransactions: [ShelloutCore.Transaction]) -> [Transaction] {
        ffiTransactions.map { t in
            Transaction(
                id: t.id,
                accountName: t.accountName,
                date: t.date,
                description: t.description,
                categoryName: t.categoryName,
                userCategory: t.userCategory,
                amount: Foundation.Decimal(string: t.amount) ?? 0,
                balance: Foundation.Decimal(string: t.balance) ?? 0,
                currency: t.currency,
                cleared: t.cleared,
                nextMonth: t.nextMonth
            )
        }
    }

    /// Returns the current month as "YYYY-MM".
    static func currentMonth() -> String {
        let now = Date()
        let cal = Calendar.current
        let y = cal.component(.year, from: now)
        let m = cal.component(.month, from: now)
        return String(format: "%d-%02d", y, m)
    }

    /// Parse a month string "YYYY-MM" into (year, month) components.
    static func parseMonth(_ m: String) -> (Int, Int)? {
        let parts = m.split(separator: "-")
        guard parts.count >= 2,
              let year = Int(parts[0]),
              let month = Int(parts[1])
        else { return nil }
        return (year, month)
    }

    /// Saves a budget allowance and returns the raw changeset bytes (if any rows changed).
    static func saveBudget(dbPath: String, category: String, month: String, amount: Foundation.Decimal) throws -> Data? {
        let bytes = try saveBudgetReturningChangeset(
            dbPath: dbPath,
            category: category,
            month: month,
            amount: "\(amount)"
        )
        return bytes
    }

    /// Deletes a budget allowance and returns the raw changeset bytes (if any rows changed).
    static func deleteBudget(dbPath: String, category: String, month: String) throws -> Data? {
        let bytes = try deleteBudgetReturningChangeset(
            dbPath: dbPath,
            category: category,
            month: month
        )
        return bytes
    }
}
