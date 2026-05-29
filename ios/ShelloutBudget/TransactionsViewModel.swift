import Foundation

/// Manages state and business logic for the transactions list view.
///
/// Extracted from `TransactionsView` to enable testing without SwiftUI.
@MainActor
@Observable
final class TransactionsViewModel: TransactionMutating, MonthPageViewModel {
    // MARK: - Public State

    var transactions: [Transaction] = []
    var allCategories: [String] = []
    var errorMessage: String?
    var selectedMonth: String
    var isLoading: Bool = true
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

    init(syncService: any SyncServiceProtocol, month: String) {
        self.syncService = syncService
        self.selectedMonth = month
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
            isLoading = false
        } catch {
            guard !Task.isCancelled else { return }
            errorMessage = error.localizedDescription
            isLoading = false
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

    // MARK: - Transaction Mutations (Optimistic)

    func categorizeTransaction(transactionId: String, category: String) {
        let trimmedCategory = category.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedCategory.isEmpty else { return }

        mutateTransaction(id: transactionId, transform: { $0.withUserCategory(trimmedCategory) }) {
            try await self.syncService.updateTransactionCategory(
                transactionId: transactionId,
                category: trimmedCategory
            )
        }
    }

    func setTransactionCleared(transactionId: String, cleared: Bool) {
        mutateTransaction(id: transactionId, transform: { $0.withCleared(cleared) }) {
            try await self.syncService.updateTransactionCleared(
                transactionId: transactionId,
                cleared: cleared
            )
        }
    }

    func setTransactionNextMonth(transactionId: String, nextMonth: Bool) {
        mutateTransaction(id: transactionId, transform: { $0.withNextMonth(nextMonth) }) {
            try await self.syncService.updateTransactionNextMonth(
                transactionId: transactionId,
                nextMonth: nextMonth
            )
        }
    }

    func setTransactionNotes(transactionId: String, notes: String?) {
        mutateTransaction(id: transactionId, transform: { $0.withNotes(notes) }) {
            try await self.syncService.updateTransactionNotes(
                transactionId: transactionId,
                notes: notes
            )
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

        bulkMutate(
            transform: { $0.withUserCategory(trimmedCategory) },
            failureMessage: { "Failed to categorize \($0) transaction(s)" }
        ) { id in
            try await self.syncService.updateTransactionCategory(
                transactionId: id,
                category: trimmedCategory
            )
        }
    }

    func bulkSetCleared(cleared: Bool) {
        bulkMutate(
            transform: { $0.withCleared(cleared) },
            failureMessage: { "Failed to update \($0) transaction(s)" }
        ) { id in
            try await self.syncService.updateTransactionCleared(
                transactionId: id,
                cleared: cleared
            )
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
