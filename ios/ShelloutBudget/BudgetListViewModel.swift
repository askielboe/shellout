import Foundation

/// Options shown in the budget editor's assistive section.
struct BudgetAssistiveOptions: Sendable {
    let needed: Decimal
    let lastMonth: Decimal
    let lastMonthLoaded: Bool
    let avg12Months: Decimal

    static let empty = BudgetAssistiveOptions(
        needed: Decimal.zero,
        lastMonth: Decimal.zero,
        lastMonthLoaded: false,
        avg12Months: Decimal.zero
    )
}

/// Manages state and business logic for the budget list view.
///
/// Extracted from `BudgetListView` to enable testing without SwiftUI.
@MainActor
@Observable
final class BudgetListViewModel {
    // MARK: - Public State

    var categorySums: [CategorySum] = []
    var categoryOrder: [String] = []
    var hiddenCategories: Set<String> = []
    var ignoredCategories: Set<String> = []
    var inflowCategories: Set<String> = []
    var transactions: [Transaction] = []
    var allCategories: [String] = []
    var errorMessage: String?
    var selectedMonth: String = currentMonth()

    // Budget editing state
    var editingCategory: String?
    var editBudgetText: String = ""
    var editAssistiveOptions: BudgetAssistiveOptions = .empty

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
            let categories = buildAllCategories(
                categoryOrder: data.categoryOrder,
                categorySums: data.categorySums,
                transactions: data.transactions
            )
            categorySums = data.categorySums
            categoryOrder = data.categoryOrder
            hiddenCategories = Set(data.hiddenCategories)
            ignoredCategories = Set(data.ignoredCategories)
            inflowCategories = Set(data.inflowCategories)
            transactions = data.transactions
            allCategories = categories
            errorMessage = nil
        } catch {
            guard !Task.isCancelled else { return }
            errorMessage = error.localizedDescription
        }
    }

    // MARK: - Month Statistics

    /// Non-ignored category sums for stats aggregation.
    private var activeCategorySums: [CategorySum] {
        categorySums.filter { !ignoredCategories.contains($0.category) }
    }

    /// Total income from inflow categories.
    var totalIncome: Decimal {
        activeCategorySums
            .filter { inflowCategories.contains($0.category) }
            .reduce(Decimal.zero) { $0 + $1.net }
    }

    /// Total spending activity from non-inflow categories.
    var totalActivity: Decimal {
        activeCategorySums
            .filter { !inflowCategories.contains($0.category) }
            .reduce(Decimal.zero) { $0 + $1.net }
    }

    /// Net = income + activity.
    var totalNet: Decimal { totalIncome + totalActivity }

    /// Sum of all budgets for non-inflow categories.
    var totalBudget: Decimal {
        activeCategorySums
            .filter { !inflowCategories.contains($0.category) }
            .reduce(Decimal.zero) { $0 + ($1.budget ?? Decimal.zero) }
    }

    /// Amount left to assign (positive) or overbudgeted (negative).
    var budgetDiff: Decimal { totalIncome - totalBudget }

    /// Sum of all obligations for non-inflow categories.
    var totalObligations: Decimal {
        activeCategorySums
            .filter { !inflowCategories.contains($0.category) }
            .reduce(Decimal.zero) { $0 + $1.obligations }
    }

    /// Sum of positive Available values across non-inflow categories.
    var totalAvailable: Decimal {
        activeCategorySums
            .filter { !inflowCategories.contains($0.category) }
            .reduce(Decimal.zero) { sum, cs in
                cs.available > Decimal.zero ? sum + cs.available : sum
            }
    }

    /// Whether any budgets have been set for this month.
    var hasBudgets: Bool {
        activeCategorySums
            .filter { !inflowCategories.contains($0.category) }
            .contains { $0.budget != nil }
    }

    // MARK: - Sections

    struct BudgetSection: Identifiable {
        let header: String
        let items: [CategorySum]
        var id: String { header }
    }

    /// Build sections from category_order. Headers are prefixed with `=`.
    var sections: [BudgetSection] {
        let sumsByCategory = Dictionary(
            categorySums.map { ($0.category, $0) },
            uniquingKeysWith: { first, _ in first }
        )

        var result: [BudgetSection] = []
        var currentHeader = "Uncategorized"
        var currentItems: [CategorySum] = []
        var placedCategories = Set<String>()

        for entry in categoryOrder {
            if entry.hasPrefix("=") {
                if !currentItems.isEmpty {
                    result.append(BudgetSection(header: currentHeader, items: currentItems))
                    currentItems = []
                }
                currentHeader = String(entry.dropFirst())
            } else {
                if hiddenCategories.contains(entry) { continue }
                if let sum = sumsByCategory[entry] {
                    currentItems.append(sum)
                    placedCategories.insert(entry)
                }
            }
        }
        if !currentItems.isEmpty {
            result.append(BudgetSection(header: currentHeader, items: currentItems))
        }

        let unplaced = categorySums.filter {
            !placedCategories.contains($0.category) && !hiddenCategories.contains($0.category)
        }
        if !unplaced.isEmpty {
            result.append(BudgetSection(header: "Other", items: unplaced))
        }

        return result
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

    // MARK: - Budget Editing

    func beginEditBudget(_ sum: CategorySum) {
        let category = sum.category
        let month = selectedMonth
        let latest = categorySums.first(where: { $0.category == category }) ?? sum

        editBudgetText = latest.budget.map(decimalInputString)
            ?? sum.budget.map(decimalInputString) ?? ""
        editAssistiveOptions = BudgetAssistiveOptions(
            needed: latest.needed,
            lastMonth: Decimal.zero,
            lastMonthLoaded: false,
            avg12Months: latest.avg12mSpending ?? Decimal.zero
        )
        editingCategory = category

        Task {
            let lastMonth = await loadLastMonthBudget(month: month, category: category)
            guard editingCategory == category else { return }
            editAssistiveOptions = BudgetAssistiveOptions(
                needed: latest.needed,
                lastMonth: lastMonth ?? Decimal.zero,
                lastMonthLoaded: true,
                avg12Months: latest.avg12mSpending ?? Decimal.zero
            )
        }
    }

    func beginEditBudget(category: String) {
        guard let sum = categorySums.first(where: { $0.category == category }) else { return }
        beginEditBudget(sum)
    }

    func budgetForCategory(_ category: String) -> Decimal? {
        categorySums.first { $0.category == category }?.budget
    }

    func saveBudget(category: String, amount: Decimal) {
        let month = selectedMonth

        // Optimistic update
        if let idx = categorySums.firstIndex(where: { $0.category == category }) {
            let original = categorySums[idx]
            categorySums[idx] = original.withBudget(amount)

            Task {
                do {
                    try await syncService.saveBudget(
                        category: category,
                        month: month,
                        amount: amount
                    )
                    loadData()
                } catch {
                    if let revertIdx = categorySums.firstIndex(where: { $0.category == category }) {
                        categorySums[revertIdx] = original
                    }
                    mutationError = error.localizedDescription
                }
            }
        } else {
            Task {
                do {
                    try await syncService.saveBudget(
                        category: category,
                        month: month,
                        amount: amount
                    )
                    loadData()
                } catch {
                    mutationError = error.localizedDescription
                }
            }
        }
    }

    func deleteBudget(category: String) {
        let month = selectedMonth

        // Optimistic update
        if let idx = categorySums.firstIndex(where: { $0.category == category }) {
            let original = categorySums[idx]
            categorySums[idx] = original.withBudget(nil)

            Task {
                do {
                    try await syncService.deleteBudget(
                        category: category,
                        month: month
                    )
                    loadData()
                } catch {
                    if let revertIdx = categorySums.firstIndex(where: { $0.category == category }) {
                        categorySums[revertIdx] = original
                    }
                    mutationError = error.localizedDescription
                }
            }
        } else {
            Task {
                do {
                    try await syncService.deleteBudget(
                        category: category,
                        month: month
                    )
                    loadData()
                } catch {
                    mutationError = error.localizedDescription
                }
            }
        }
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
                loadData()
            } catch {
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

    // MARK: - Multi-Select

    func toggleSelection(_ id: String) {
        if selectedTransactionIds.contains(id) {
            selectedTransactionIds.remove(id)
        } else {
            selectedTransactionIds.insert(id)
        }
    }

    func selectAll(from transactions: [Transaction]) {
        selectedTransactionIds = Set(transactions.map(\.id))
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

    // MARK: - Transaction Filtering

    func transactionsForCategory(_ category: String) -> [Transaction] {
        // Server already filters transactions to the selected month,
        // so we only need to filter by category here.
        transactions.filter { $0.displayCategory == category }
            .sorted { $0.date > $1.date }
    }

    // MARK: - Private Helpers

    private func loadLastMonthBudget(month: String, category: String) async -> Decimal? {
        guard let previousMonth = monthBefore(month) else { return nil }
        do {
            let data = try await syncService.fetchBudgetViewData(month: previousMonth)
            return data.categorySums.first(where: { $0.category == category })?.budget
        } catch {
            return nil
        }
    }

    private func decimalInputString(_ value: Decimal) -> String {
        NSDecimalNumber(decimal: value).stringValue
    }

    private func buildAllCategories(
        categoryOrder: [String],
        categorySums: [CategorySum],
        transactions: [Transaction]
    ) -> [String] {
        var names = Set<String>()

        for entry in categoryOrder where !entry.hasPrefix("=") {
            let trimmed = entry.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                names.insert(trimmed)
            }
        }
        for sum in categorySums {
            let trimmed = sum.category.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                names.insert(trimmed)
            }
        }
        for transaction in transactions {
            let trimmed = transaction.displayCategory.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                names.insert(trimmed)
            }
        }

        return names.sorted {
            $0.localizedCaseInsensitiveCompare($1) == .orderedAscending
        }
    }
}
