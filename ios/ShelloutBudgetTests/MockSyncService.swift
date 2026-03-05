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
    var updateNotesError: Error?
    var validateConnectionResult: String?

    // Schedule responses
    var schedulesData: [ScheduledTransaction] = []
    var suggestionsData: SuggestionsResponse = SuggestionsResponse(suggestions: [], ignored: [])
    var matchedTransactionIdsData: Set<String> = []
    var fetchSchedulesError: Error?
    var createScheduleError: Error?
    var updateScheduleError: Error?
    var deleteScheduleError: Error?
    var matchTransactionError: Error?
    var fetchSuggestionsError: Error?
    var ignoreSuggestionError: Error?

    // MARK: - Call tracking

    var savedBudgets: [(category: String, month: String, amount: Decimal)] = []
    var deletedBudgets: [(category: String, month: String)] = []
    var categorizedTransactions: [(id: String, category: String)] = []
    var clearedTransactions: [(id: String, cleared: Bool)] = []
    var nextMonthTransactions: [(id: String, nextMonth: Bool)] = []
    var notesTransactions: [(id: String, notes: String?)] = []
    var fetchedMonths: [String] = []
    var validateConnectionCalled = false

    // Schedule call tracking
    var createdSchedules: [ScheduledTransaction] = []
    var updatedSchedules: [ScheduledTransaction] = []
    var deletedScheduleIds: [String] = []
    var matchedPairs: [(scheduleId: String, transactionId: String)] = []
    var ignoredSuggestionIds: [String] = []
    var fetchSchedulesCalled = false
    var fetchSuggestionsCalled = false
    var fetchMatchedIdsCalled = false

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

    func updateTransactionNotes(transactionId: String, notes: String?) async throws {
        notesTransactions.append((id: transactionId, notes: notes))
        if let error = updateNotesError {
            throw error
        }
    }

    // MARK: - Schedules

    func fetchSchedules() async throws -> [ScheduledTransaction] {
        fetchSchedulesCalled = true
        if let error = fetchSchedulesError { throw error }
        return schedulesData
    }

    func createSchedule(_ schedule: ScheduledTransaction) async throws {
        createdSchedules.append(schedule)
        if let error = createScheduleError { throw error }
    }

    func updateSchedule(_ schedule: ScheduledTransaction) async throws {
        updatedSchedules.append(schedule)
        if let error = updateScheduleError { throw error }
    }

    func deleteSchedule(id: String) async throws {
        deletedScheduleIds.append(id)
        if let error = deleteScheduleError { throw error }
    }

    func matchTransaction(scheduleId: String, transactionId: String) async throws {
        matchedPairs.append((scheduleId: scheduleId, transactionId: transactionId))
        if let error = matchTransactionError { throw error }
    }

    func fetchSuggestions() async throws -> SuggestionsResponse {
        fetchSuggestionsCalled = true
        if let error = fetchSuggestionsError { throw error }
        return suggestionsData
    }

    func ignoreSuggestion(id: String) async throws {
        ignoredSuggestionIds.append(id)
        if let error = ignoreSuggestionError { throw error }
    }

    func fetchMatchedTransactionIds() async throws -> Set<String> {
        fetchMatchedIdsCalled = true
        return matchedTransactionIdsData
    }
}
