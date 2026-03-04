import Foundation
@testable import ShelloutBudget

/// In-memory mock for `SyncServiceProtocol` used in ViewModel tests.
///
/// Configure responses via properties, inspect calls via tracking arrays.
@MainActor
final class MockSyncService: SyncServiceProtocol, @unchecked Sendable {
    // MARK: - Configurable responses

    var budgetViewData: BudgetViewData = .empty
    var fetchError: Error?
    var saveBudgetError: Error?
    var deleteBudgetError: Error?
    var updateCategoryError: Error?
    var updateClearedError: Error?
    var updateNextMonthError: Error?
    var validateConnectionResult: String?

    // MARK: - Call tracking

    var savedBudgets: [(category: String, month: String, amount: Decimal)] = []
    var deletedBudgets: [(category: String, month: String)] = []
    var categorizedTransactions: [(id: String, category: String)] = []
    var clearedTransactions: [(id: String, cleared: Bool)] = []
    var nextMonthTransactions: [(id: String, nextMonth: Bool)] = []
    var fetchedMonths: [String] = []
    var validateConnectionCalled = false

    // MARK: - Protocol conformance

    func validateConnection() async -> String? {
        validateConnectionCalled = true
        return validateConnectionResult
    }

    func fetchBudgetViewData(month: String) async throws -> BudgetViewData {
        fetchedMonths.append(month)
        if let error = fetchError {
            throw error
        }
        return budgetViewData
    }

    func saveBudget(category: String, month: String, amount: Decimal) async throws {
        savedBudgets.append((category: category, month: month, amount: amount))
        if let error = saveBudgetError {
            throw error
        }
    }

    func deleteBudget(category: String, month: String) async throws {
        deletedBudgets.append((category: category, month: month))
        if let error = deleteBudgetError {
            throw error
        }
    }

    func updateTransactionCategory(transactionId: String, category: String) async throws {
        categorizedTransactions.append((id: transactionId, category: category))
        if let error = updateCategoryError {
            throw error
        }
    }

    func updateTransactionCleared(transactionId: String, cleared: Bool) async throws {
        clearedTransactions.append((id: transactionId, cleared: cleared))
        if let error = updateClearedError {
            throw error
        }
    }

    func updateTransactionNextMonth(transactionId: String, nextMonth: Bool) async throws {
        nextMonthTransactions.append((id: transactionId, nextMonth: nextMonth))
        if let error = updateNextMonthError {
            throw error
        }
    }
}
