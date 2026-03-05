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
    var selectedAccount: String?
    var editingTransaction: Transaction?

    // Non-destructive error alert for mutations
    var mutationError: String?

    // Multi-select state
    var isSelectMode: Bool = false
    var selectedTransactionIds: Set<String> = []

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

    /// Unique account names from loaded transactions, sorted alphabetically.
    var availableAccounts: [String] {
        let names = Set(
            transactions
                .map { $0.accountName.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
        )
        return names.sorted {
            $0.localizedCaseInsensitiveCompare($1) == .orderedAscending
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

        if let account = selectedAccount, transaction.accountName != account {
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

    // MARK: - Transaction Mutations (Optimistic)

    func categorizeTransaction(transactionId: String, category: String) {
        let trimmedCategory = category.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedCategory.isEmpty else { return }

        guard let idx = transactions.firstIndex(where: { $0.id == transactionId }) else { return }
        let original = transactions[idx]

        // Optimistic update
        transactions[idx] = original.withUserCategory(trimmedCategory)

        Task {
            do {
                try await syncService.updateTransactionCategory(
                    transactionId: transactionId,
                    category: trimmedCategory
                )
                // Background refresh for server-computed values
                loadData()
            } catch {
                // Revert on failure
                if let revertIdx = transactions.firstIndex(where: { $0.id == transactionId }) {
                    transactions[revertIdx] = original
                }
                mutationError = error.localizedDescription
            }
        }
    }

    func setTransactionCleared(transactionId: String, cleared: Bool) {
        guard let idx = transactions.firstIndex(where: { $0.id == transactionId }) else { return }
        let original = transactions[idx]

        // Optimistic update
        transactions[idx] = original.withCleared(cleared)

        Task {
            do {
                try await syncService.updateTransactionCleared(
                    transactionId: transactionId,
                    cleared: cleared
                )
                loadData()
            } catch {
                if let revertIdx = transactions.firstIndex(where: { $0.id == transactionId }) {
                    transactions[revertIdx] = original
                }
                mutationError = error.localizedDescription
            }
        }
    }

    func setTransactionNextMonth(transactionId: String, nextMonth: Bool) {
        guard let idx = transactions.firstIndex(where: { $0.id == transactionId }) else { return }
        let original = transactions[idx]

        // Optimistic update
        transactions[idx] = original.withNextMonth(nextMonth)

        Task {
            do {
                try await syncService.updateTransactionNextMonth(
                    transactionId: transactionId,
                    nextMonth: nextMonth
                )
                loadData()
            } catch {
                if let revertIdx = transactions.firstIndex(where: { $0.id == transactionId }) {
                    transactions[revertIdx] = original
                }
                mutationError = error.localizedDescription
            }
        }
    }

    func setTransactionNotes(transactionId: String, notes: String?) {
        guard let idx = transactions.firstIndex(where: { $0.id == transactionId }) else { return }
        let original = transactions[idx]

        // Optimistic update
        transactions[idx] = original.withNotes(notes)

        Task {
            do {
                try await syncService.updateTransactionNotes(
                    transactionId: transactionId,
                    notes: notes
                )
                loadData()
            } catch {
                if let revertIdx = transactions.firstIndex(where: { $0.id == transactionId }) {
                    transactions[revertIdx] = original
                }
                mutationError = error.localizedDescription
            }
        }
    }

    // MARK: - Multi-Select

    func toggleSelection(_ id: String) {
        if selectedTransactionIds.contains(id) {
            selectedTransactionIds.remove(id)
        } else {
            selectedTransactionIds.insert(id)
        }
    }

    func selectAll(from filtered: [Transaction]) {
        selectedTransactionIds = Set(filtered.map(\.id))
    }

    func clearSelection() {
        selectedTransactionIds.removeAll()
    }

    func exitSelectMode() {
        isSelectMode = false
        clearSelection()
    }

    func bulkCategorize(category: String) {
        let trimmedCategory = category.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedCategory.isEmpty else { return }

        let ids = selectedTransactionIds
        // Snapshot originals for revert
        var originals: [String: Transaction] = [:]
        for id in ids {
            guard let idx = transactions.firstIndex(where: { $0.id == id }) else { continue }
            originals[id] = transactions[idx]
            transactions[idx] = transactions[idx].withUserCategory(trimmedCategory)
        }

        exitSelectMode()

        Task {
            var failedIds: [String] = []
            for id in ids {
                do {
                    try await syncService.updateTransactionCategory(
                        transactionId: id,
                        category: trimmedCategory
                    )
                } catch {
                    failedIds.append(id)
                }
            }
            if !failedIds.isEmpty {
                // Revert failed ones
                for id in failedIds {
                    if let original = originals[id],
                       let idx = transactions.firstIndex(where: { $0.id == id }) {
                        transactions[idx] = original
                    }
                }
                mutationError = "Failed to categorize \(failedIds.count) transaction(s)"
            }
            loadData()
        }
    }

    func bulkSetCleared(cleared: Bool) {
        let ids = selectedTransactionIds
        var originals: [String: Transaction] = [:]
        for id in ids {
            guard let idx = transactions.firstIndex(where: { $0.id == id }) else { continue }
            originals[id] = transactions[idx]
            transactions[idx] = transactions[idx].withCleared(cleared)
        }

        exitSelectMode()

        Task {
            var failedIds: [String] = []
            for id in ids {
                do {
                    try await syncService.updateTransactionCleared(
                        transactionId: id,
                        cleared: cleared
                    )
                } catch {
                    failedIds.append(id)
                }
            }
            if !failedIds.isEmpty {
                for id in failedIds {
                    if let original = originals[id],
                       let idx = transactions.firstIndex(where: { $0.id == id }) {
                        transactions[idx] = original
                    }
                }
                mutationError = "Failed to update \(failedIds.count) transaction(s)"
            }
            loadData()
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
