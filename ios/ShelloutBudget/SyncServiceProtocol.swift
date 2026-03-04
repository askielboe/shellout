import Foundation

/// Defines the contract for communicating with the shellout-server REST API.
///
/// Extracted to enable testing with mock implementations.
protocol SyncServiceProtocol: Sendable {
    /// Validates the connection by fetching the health endpoint.
    /// Returns nil on success, or an error message on failure.
    func validateConnection() async -> String?

    /// Fetches budget view data for a given month from the server.
    func fetchBudgetViewData(month: String) async throws -> BudgetViewData

    /// Saves a budget amount for a category and month on the server.
    func saveBudget(category: String, month: String, amount: Decimal) async throws

    /// Deletes a budget for a category and month on the server.
    func deleteBudget(category: String, month: String) async throws

    /// Updates the user category for a transaction on the server.
    func updateTransactionCategory(transactionId: String, category: String) async throws

    /// Updates cleared status for a transaction on the server.
    func updateTransactionCleared(transactionId: String, cleared: Bool) async throws

    /// Updates next-month flag for a transaction on the server.
    func updateTransactionNextMonth(transactionId: String, nextMonth: Bool) async throws
}
