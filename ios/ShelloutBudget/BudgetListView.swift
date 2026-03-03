import SwiftUI

/// Displays budget categories grouped by headers, showing Available amounts.
struct BudgetListView: View {
    let databaseURL: URL
    @ObservedObject var syncService: SyncService
    let onReset: () -> Void

    @State private var categorySums: [CategorySum] = []
    @State private var categoryOrder: [String] = []
    @State private var hiddenCategories: Set<String> = []
    @State private var ignoredCategories: Set<String> = []
    @State private var inflowCategories: Set<String> = []
    @State private var transactions: [Transaction] = []
    @State private var errorMessage: String?
    @State private var selectedMonth: String = CoreBridge.currentMonth()

    // Budget editing state
    @State private var editingCategory: String?
    @State private var editBudgetText: String = ""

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
                    Button("Disconnect", action: onReset)
                }
            }
            .refreshable { loadData() }
            .onAppear { loadData() }
            .onChange(of: syncService.lastSyncDate) {
                loadData()
            }
            .sheet(item: $editingCategory) { category in
                BudgetEditorSheet(
                    category: category,
                    month: selectedMonth,
                    currentBudget: budgetForCategory(category),
                    initialText: editBudgetText,
                    onSave: { amount in saveBudget(category: category, amount: amount) },
                    onDelete: { deleteBudget(category: category) }
                )
            }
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
                        .swipeActions(edge: .trailing) {
                            if !inflowCategories.contains(item.category) {
                                Button {
                                    beginEditBudget(item)
                                } label: {
                                    Label("Budget", systemImage: "dollarsign.circle")
                                }
                                .tint(.blue)
                            }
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
                Text("\(sum.category) \u{2193}")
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
                VStack(alignment: .trailing, spacing: 2) {
                    Text(formatAmount(sum.available))
                        .monospacedDigit()
                        .foregroundStyle(isIgnored ? .secondary : amountColor(sum.available))
                    if let budget = sum.budget {
                        Text("Budget: \(formatAmount(budget))")
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                }
            }
        }
    }

    // MARK: - Budget Editing

    private func beginEditBudget(_ sum: CategorySum) {
        if let budget = sum.budget {
            editBudgetText = "\(budget)"
        } else {
            editBudgetText = ""
        }
        editingCategory = sum.category
    }

    private func budgetForCategory(_ category: String) -> Decimal? {
        categorySums.first { $0.category == category }?.budget
    }

    private func saveBudget(category: String, amount: Decimal) {
        let dbPath = databaseURL.path
        let month = selectedMonth
        Task.detached {
            do {
                let changeset = try CoreBridge.saveBudget(
                    dbPath: dbPath,
                    category: category,
                    month: month,
                    amount: amount
                )
                if let changeset {
                    try await syncService.push(changeset: changeset)
                }
            } catch {
                let msg = error.localizedDescription
                await MainActor.run { errorMessage = msg }
            }
            await MainActor.run { loadData() }
        }
    }

    private func deleteBudget(category: String) {
        let dbPath = databaseURL.path
        let month = selectedMonth
        Task.detached {
            do {
                let changeset = try CoreBridge.deleteBudget(
                    dbPath: dbPath,
                    category: category,
                    month: month
                )
                if let changeset {
                    try await syncService.push(changeset: changeset)
                }
            } catch {
                let msg = error.localizedDescription
                await MainActor.run { errorMessage = msg }
            }
            await MainActor.run { loadData() }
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

    private func loadData() {
        let dbPath = databaseURL.path
        let month = selectedMonth
        Task.detached {
            do {
                let data = try CoreBridge.loadBudgetData(dbPath: dbPath, month: month)
                let sums = CoreBridge.convertCategorySums(data.categorySums)
                let order = data.categoryOrder
                let hidden = Set(data.hiddenCategories)
                let ignored = Set(data.ignoredCategories)
                let inflow = Set(data.inflowCategories)
                let txns = CoreBridge.convertTransactions(data.transactions)
                await MainActor.run {
                    categorySums = sums
                    categoryOrder = order
                    hiddenCategories = hidden
                    ignoredCategories = ignored
                    inflowCategories = inflow
                    transactions = txns
                    errorMessage = nil
                }
            } catch {
                let msg = error.localizedDescription
                await MainActor.run {
                    errorMessage = msg
                }
            }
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
        guard let (year, month) = CoreBridge.parseMonth(selectedMonth) else {
            return selectedMonth
        }
        let date = DateComponents(calendar: .current, year: year, month: month).date ?? Date()
        let formatter = DateFormatter()
        formatter.dateFormat = "MMMM yyyy"
        return formatter.string(from: date)
    }

    private func previousMonth() {
        guard let (year, month) = CoreBridge.parseMonth(selectedMonth) else { return }
        if month <= 1 {
            selectedMonth = String(format: "%d-12", year - 1)
        } else {
            selectedMonth = String(format: "%d-%02d", year, month - 1)
        }
        loadData()
    }

    private func nextMonth() {
        guard let (year, month) = CoreBridge.parseMonth(selectedMonth) else { return }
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

// MARK: - Budget Editor Sheet

/// Sheet for editing a category's budget amount.
struct BudgetEditorSheet: View {
    let category: String
    let month: String
    let currentBudget: Decimal?
    let initialText: String
    let onSave: (Decimal) -> Void
    let onDelete: () -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var amountText: String = ""
    @FocusState private var isFocused: Bool

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Amount", text: $amountText)
                        #if os(iOS)
                        .keyboardType(.decimalPad)
                        #endif
                        .focused($isFocused)
                } header: {
                    Text("Monthly budget for \(category)")
                }

                if currentBudget != nil {
                    Section {
                        Button("Remove Budget", role: .destructive) {
                            onDelete()
                            dismiss()
                        }
                    }
                }
            }
            .navigationTitle("Set Budget")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        if let amount = Decimal(string: amountText), amount > 0 {
                            onSave(amount)
                        }
                        dismiss()
                    }
                    .disabled(Decimal(string: amountText) == nil && !amountText.isEmpty)
                }
            }
            .onAppear {
                amountText = initialText
                isFocused = true
            }
        }
        .presentationDetents([.medium])
    }
}

// MARK: - String + Identifiable for sheet binding

extension String: @retroactive Identifiable {
    public var id: String { self }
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
                    Text("\u{00B7} \(t.accountName)")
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
