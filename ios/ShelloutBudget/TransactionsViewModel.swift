import Foundation

/// Manages state and business logic for the transactions list view.
///
/// Extracted from `TransactionsView` to enable testing without SwiftUI.
@MainActor
@Observable
final class TransactionsViewModel {
    // MARK: - Public State

    var transactions: [Transaction] = []
    var allCategories: [String] = []
    var errorMessage: String?
    var selectedMonth: String = currentMonth()
    var searchText: String = ""
    var showOnlyUncleared: Bool = false
    var editingTransaction: Transaction?

    // Non-destructive error alert for mutations
    var mutationError: String?

    // MARK: - Private

    private let syncService: any SyncServiceProtocol
    private var loadTask: Task<Void, Never>?

    init(syncService: any SyncServiceProtocol) {
        self.syncService = syncService
    }

    // MARK: - Data Loading

    func loadData() {
        loadTask?.cancel()
        loadTask = Task { await performLoad() }
    }

    func cancelLoad() {
        loadTask?.cancel()
    }

    func performLoad() async {
        let month = selectedMonth
        do {
            let data = try await syncService.fetchBudgetViewData(month: month)
            guard !Task.isCancelled else { return }
            let categories = buildAllCategories(transactions: data.transactions)
            transactions = data.transactions
            allCategories = categories
            errorMessage = nil
        } catch {
            guard !Task.isCancelled else { return }
            errorMessage = error.localizedDescription
        }
    }

    // MARK: - Filtered & Grouped

    func computeFilteredTransactions() -> [Transaction] {
        transactions
            .filter { $0.effectiveMonth == selectedMonth }
            .sorted { lhs, rhs in
                if lhs.date == rhs.date {
                    return lhs.id > rhs.id
                }
                return lhs.date > rhs.date
            }
            .filter(matchesActiveFilters)
    }

    func computeGrouped(_ filtered: [Transaction]) -> [(day: String, items: [Transaction])] {
        let grouped = Dictionary(grouping: filtered) { transaction in
            String(transaction.date.prefix(10))
        }

        return grouped
            .keys
            .sorted(by: >)
            .map { day in
                (day: day, items: grouped[day] ?? [])
            }
    }

    func matchesActiveFilters(_ transaction: Transaction) -> Bool {
        if showOnlyUncleared && transaction.cleared {
            return false
        }

        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else {
            return true
        }

        let normalizedQuery = query.lowercased()
        let searchable = [
            transaction.description,
            transaction.displayCategory,
            transaction.accountName,
            transaction.currency,
            "\(transaction.amount)",
        ].map { $0.lowercased() }

        return searchable.contains { $0.contains(normalizedQuery) }
    }

    // MARK: - Month Navigation

    var monthTitle: String {
        guard let (year, month) = parseMonth(selectedMonth) else {
            return selectedMonth
        }
        let date = DateComponents(calendar: .current, year: year, month: month).date ?? Date()
        return Formatters.monthYear.string(from: date)
    }

    func previousMonth() {
        guard let (year, month) = parseMonth(selectedMonth) else { return }
        if month <= 1 {
            selectedMonth = String(format: "%d-12", year - 1)
        } else {
            selectedMonth = String(format: "%d-%02d", year, month - 1)
        }
        loadData()
    }

    func nextMonth() {
        guard let (year, month) = parseMonth(selectedMonth) else { return }
        if month >= 12 {
            selectedMonth = String(format: "%d-01", year + 1)
        } else {
            selectedMonth = String(format: "%d-%02d", year, month + 1)
        }
        loadData()
    }

    // MARK: - Transaction Mutations

    func categorizeTransaction(transactionId: String, category: String) {
        let trimmedCategory = category.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedCategory.isEmpty else { return }

        Task {
            do {
                try await syncService.updateTransactionCategory(
                    transactionId: transactionId,
                    category: trimmedCategory
                )
                loadData()
            } catch {
                mutationError = error.localizedDescription
            }
        }
    }

    func setTransactionCleared(transactionId: String, cleared: Bool) {
        Task {
            do {
                try await syncService.updateTransactionCleared(
                    transactionId: transactionId,
                    cleared: cleared
                )
                loadData()
            } catch {
                mutationError = error.localizedDescription
            }
        }
    }

    // MARK: - Private Helpers

    private func buildAllCategories(transactions: [Transaction]) -> [String] {
        let names = Set(
            transactions
                .map { $0.displayCategory.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
        )
        return names.sorted {
            $0.localizedCaseInsensitiveCompare($1) == .orderedAscending
        }
    }
}
