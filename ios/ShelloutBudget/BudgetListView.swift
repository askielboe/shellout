import SwiftUI

/// Displays budget categories grouped by headers, showing Available amounts.
struct BudgetListView: View {
    let databaseURL: URL
    let onReset: () -> Void

    @State private var categorySums: [CategorySum] = []
    @State private var categoryOrder: [String] = []
    @State private var hiddenCategories: Set<String> = []
    @State private var ignoredCategories: Set<String> = []
    @State private var inflowCategories: Set<String> = []
    @State private var transactions: [Transaction] = []
    @State private var lastModified: Date?
    @State private var errorMessage: String?
    @State private var selectedMonth: String = BudgetCalculator.currentMonth()

    var body: some View {
        NavigationStack {
            Group {
                if let errorMessage {
                    ContentUnavailableView {
                        Label("Error", systemImage: "exclamationmark.triangle")
                    } description: {
                        Text(errorMessage)
                    } actions: {
                        Button("Retry") { loadData() }
                    }
                } else {
                    budgetList
                }
            }
            .navigationTitle(monthTitle)
            .toolbar {
                ToolbarItem(placement: .navigation) {
                    Button(action: previousMonth) {
                        Image(systemName: "chevron.left")
                    }
                }
                ToolbarItem(placement: .primaryAction) {
                    Button(action: nextMonth) {
                        Image(systemName: "chevron.right")
                    }
                }
                ToolbarItem(placement: .secondaryAction) {
                    Button("Change Database", action: onReset)
                }
            }
            .refreshable { loadData() }
            .onAppear { loadData() }
        }
    }

    // MARK: - Budget List

    private var budgetList: some View {
        List {
            ForEach(sections, id: \.header) { section in
                Section(header: Text(section.header)) {
                    ForEach(section.items, id: \.category) { item in
                        NavigationLink {
                            CategoryTransactionsView(
                                category: item.category,
                                month: selectedMonth,
                                transactions: transactionsForCategory(item.category),
                                sum: item,
                                isInflow: inflowCategories.contains(item.category)
                            )
                        } label: {
                            categoryRow(item)
                        }
                    }
                }
            }
        }
        #if os(iOS)
        .listStyle(.insetGrouped)
        #endif
    }

    private func categoryRow(_ sum: CategorySum) -> some View {
        let isInflow = inflowCategories.contains(sum.category)
        let isIgnored = ignoredCategories.contains(sum.category)

        return HStack {
            if isInflow {
                Text("\(sum.category) ↓")
                    .foregroundStyle(isIgnored ? .secondary : .primary)
            } else {
                Text(sum.category)
                    .foregroundStyle(isIgnored ? .secondary : .primary)
            }
            Spacer()
            if isInflow {
                Text(formatAmount(sum.net))
                    .monospacedDigit()
                    .foregroundStyle(.primary)
            } else {
                Text(formatAmount(sum.available))
                    .monospacedDigit()
                    .foregroundStyle(isIgnored ? .secondary : amountColor(sum.available))
            }
        }
    }

    // MARK: - Transaction Filtering

    private func transactionsForCategory(_ category: String) -> [Transaction] {
        transactions.filter { t in
            t.displayCategory == category && t.effectiveMonth == selectedMonth
        }
        .sorted { $0.date > $1.date }
    }

    // MARK: - Data Loading

    /// Copies the database to a local temporary path so SQLite can operate
    /// without iCloud Drive's virtual-filesystem interference.
    private func localCopy(of remoteURL: URL) throws -> URL {
        let fm = FileManager.default
        let tmp = fm.temporaryDirectory.appendingPathComponent("shellout_budget.db")
        if fm.fileExists(atPath: tmp.path) {
            try fm.removeItem(at: tmp)
        }
        try fm.copyItem(at: remoteURL, to: tmp)
        return tmp
    }

    private func loadData() {
        do {
            let localURL = try localCopy(of: databaseURL)
            let reader = try DatabaseReader(url: localURL)
            lastModified = (try? FileManager.default.attributesOfItem(atPath: databaseURL.path))?[.modificationDate] as? Date

            transactions = try reader.loadTransactions()
            let allBudgets = try reader.loadAllBudgets()
            let schedules = try reader.loadSchedules()
            let targets = try reader.loadCategoryTargets()
            let budgetStartDate = try reader.loadBudgetStartDate()

            categoryOrder = try reader.loadCategoryOrder()
            hiddenCategories = try reader.loadHiddenCategories()
            ignoredCategories = try reader.loadIgnoredCategories()
            inflowCategories = try reader.loadInflowCategories()

            categorySums = BudgetCalculator.calculateCategorySums(
                transactions: transactions,
                allBudgets: allBudgets,
                schedules: schedules,
                targets: targets,
                inflowCategories: inflowCategories,
                budgetStartDate: budgetStartDate,
                month: selectedMonth
            )
            errorMessage = nil
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    // MARK: - Sections from category_order

    struct BudgetSection: Identifiable {
        let header: String
        let items: [CategorySum]
        var id: String { header }
    }

    /// Build sections from category_order. Headers are prefixed with `=`.
    private var sections: [BudgetSection] {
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
                // Flush previous section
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
        // Flush final section
        if !currentItems.isEmpty {
            result.append(BudgetSection(header: currentHeader, items: currentItems))
        }

        // Add unplaced categories
        let unplaced = categorySums.filter {
            !placedCategories.contains($0.category) && !hiddenCategories.contains($0.category)
        }
        if !unplaced.isEmpty {
            result.append(BudgetSection(header: "Other", items: unplaced))
        }

        return result
    }

    // MARK: - Month Navigation

    private var monthTitle: String {
        guard let (year, month) = BudgetCalculator.parseMonth(selectedMonth) else {
            return selectedMonth
        }
        let date = DateComponents(calendar: .current, year: year, month: month).date ?? Date()
        let formatter = DateFormatter()
        formatter.dateFormat = "MMMM yyyy"
        return formatter.string(from: date)
    }

    private func previousMonth() {
        guard let (year, month) = BudgetCalculator.parseMonth(selectedMonth) else { return }
        if month <= 1 {
            selectedMonth = String(format: "%d-12", year - 1)
        } else {
            selectedMonth = String(format: "%d-%02d", year, month - 1)
        }
        loadData()
    }

    private func nextMonth() {
        guard let (year, month) = BudgetCalculator.parseMonth(selectedMonth) else { return }
        if month >= 12 {
            selectedMonth = String(format: "%d-01", year + 1)
        } else {
            selectedMonth = String(format: "%d-%02d", year, month + 1)
        }
        loadData()
    }

    // MARK: - Formatting

    private func formatAmount(_ value: Decimal) -> String {
        var rounded = Decimal()
        var val = value
        NSDecimalRound(&rounded, &val, 2, .plain)
        let normalized = rounded == 0 || rounded.isZero ? Decimal.zero : rounded
        let formatter = NumberFormatter()
        formatter.numberStyle = .decimal
        formatter.minimumFractionDigits = 2
        formatter.maximumFractionDigits = 2
        return formatter.string(from: normalized as NSDecimalNumber) ?? "0.00"
    }

    private func amountColor(_ value: Decimal) -> Color {
        var val = value
        var rounded = Decimal()
        NSDecimalRound(&rounded, &val, 2, .plain)
        if rounded < 0 { return .red }
        if rounded > 0 { return .green }
        return .primary
    }
}

// MARK: - Category Transactions View

/// Shows transactions for a specific category in the selected month.
struct CategoryTransactionsView: View {
    let category: String
    let month: String
    let transactions: [Transaction]
    let sum: CategorySum
    let isInflow: Bool

    var body: some View {
        List {
            Section {
                HStack {
                    Text("Activity")
                    Spacer()
                    Text(formatAmount(sum.net))
                        .monospacedDigit()
                        .foregroundStyle(isInflow ? .primary : amountColor(sum.net))
                }
                if !isInflow {
                    if let budget = sum.budget {
                        HStack {
                            Text("Budget")
                            Spacer()
                            Text(formatAmount(budget))
                                .monospacedDigit()
                        }
                    }
                    HStack {
                        Text("Available")
                        Spacer()
                        Text(formatAmount(sum.available))
                            .monospacedDigit()
                            .foregroundStyle(amountColor(sum.available))
                    }
                }
            }

            Section("Transactions") {
                if transactions.isEmpty {
                    Text("No transactions this month")
                        .foregroundStyle(.secondary)
                } else {
                    ForEach(transactions, id: \.id) { t in
                        transactionRow(t)
                    }
                }
            }
        }
        .navigationTitle(category)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
    }

    private func transactionRow(_ t: Transaction) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(t.description)
                    .lineLimit(1)
                Spacer()
                Text(formatAmount(t.amount))
                    .monospacedDigit()
                    .foregroundStyle(amountColor(t.amount))
            }
            HStack {
                Text(formatDate(t.date))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                if !t.accountName.isEmpty {
                    Text("· \(t.accountName)")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Spacer()
                if t.cleared {
                    Image(systemName: "checkmark")
                        .font(.caption)
                        .foregroundStyle(.green)
                }
                if t.nextMonth {
                    Image(systemName: "arrow.right")
                        .font(.caption)
                        .foregroundStyle(.orange)
                }
            }
        }
    }

    private func formatDate(_ dateStr: String) -> String {
        // Date is "YYYY-MM-DDT..." — show just the day
        let prefix = String(dateStr.prefix(10))
        return prefix
    }

    private func formatAmount(_ value: Decimal) -> String {
        let normalized = value == 0 ? 0 : value
        let formatter = NumberFormatter()
        formatter.numberStyle = .decimal
        formatter.minimumFractionDigits = 2
        formatter.maximumFractionDigits = 2
        return formatter.string(from: normalized as NSDecimalNumber) ?? "0.00"
    }

    private func amountColor(_ value: Decimal) -> Color {
        var val = value
        var rounded = Decimal()
        NSDecimalRound(&rounded, &val, 2, .plain)
        if rounded < 0 { return .red }
        if rounded > 0 { return .green }
        return .primary
    }
}
