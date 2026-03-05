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

    /// Updates notes for a transaction on the server.
    func updateTransactionNotes(transactionId: String, notes: String?) async throws

    // MARK: - Schedules

    /// Fetches all scheduled transactions from the server.
    func fetchSchedules() async throws -> [ScheduledTransaction]

    /// Creates a new scheduled transaction on the server.
    func createSchedule(_ schedule: ScheduledTransaction) async throws

    /// Updates an existing scheduled transaction on the server.
    func updateSchedule(_ schedule: ScheduledTransaction) async throws

    /// Deletes a scheduled transaction by ID.
    func deleteSchedule(id: String) async throws

    /// Records a match between a schedule and a transaction.
    func matchTransaction(scheduleId: String, transactionId: String) async throws

    /// Fetches recurring suggestions (active and ignored).
    func fetchSuggestions() async throws -> SuggestionsResponse

    /// Ignores a recurring suggestion by ID.
    func ignoreSuggestion(id: String) async throws

    /// Fetches the set of transaction IDs already matched to schedules.
    func fetchMatchedTransactionIds() async throws -> Set<String>
}
