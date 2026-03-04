import SwiftUI

/// Lists transactions for the selected month with search and quick totals.
struct TransactionsView: View {
    var syncService: SyncService
    let onReset: () -> Void

    @State private var transactions: [Transaction] = []
    @State private var allCategories: [String] = []
    @State private var errorMessage: String?
    @State private var selectedMonth: String = currentMonth()
    @State private var searchText: String = ""
    @State private var showOnlyUncleared: Bool = false
    @State private var editingTransaction: Transaction?

    // Task cancellation
    @State private var loadTask: Task<Void, Never>?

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
                    transactionsList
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
                    Menu {
                        Toggle(isOn: $showOnlyUncleared) {
                            Label("Uncleared Only", systemImage: "checkmark.circle")
                        }
                        Button("Disconnect", role: .destructive, action: onReset)
                    } label: {
                        Image(systemName: "ellipsis.circle")
                    }
                }
            }
            .searchable(text: $searchText, prompt: "Search payee, category, account")
            .sheet(item: $editingTransaction) { transaction in
                TransactionCategorySheet(
                    transaction: transaction,
                    allCategories: allCategories
                ) { newCategory in
                    categorizeTransaction(transactionId: transaction.id, category: newCategory)
                }
            }
            .refreshable { await performLoad() }
            .onAppear { loadData() }
            .onDisappear { loadTask?.cancel() }
        }
    }

    private var transactionsList: some View {
        // Compute filtered transactions once, then derive all summary values
        // from it. Avoids re-evaluating the filter+sort chain per consumer.
        let filtered = computeFilteredTransactions()
        let inflow = filtered.reduce(Decimal.zero) { $0 + ($1.amount > 0 ? $1.amount : 0) }
        let outflow = filtered.reduce(Decimal.zero) { $0 + ($1.amount < 0 ? $1.amount : 0) }
        let net = filtered.reduce(Decimal.zero) { $0 + $1.amount }
        let grouped = computeGrouped(filtered)

        return List {
            Section {
                summaryRow(label: "Transactions", value: "\(filtered.count)", color: .primary)
                summaryRow(label: "Inflow", value: formatAmount(inflow), color: amountColor(inflow))
                summaryRow(label: "Outflow", value: formatAmount(outflow), color: amountColor(outflow))
                summaryRow(label: "Net", value: formatAmount(net), color: amountColor(net))
            }

            ForEach(grouped, id: \.day) { group in
                Section(header: Text(formatDayTitle(group.day))) {
                    ForEach(group.items, id: \.id) { transaction in
                        NavigationLink {
                            TransactionDetailView(transaction: transaction)
                        } label: {
                            transactionRow(transaction)
                        }
                        .swipeActions(edge: .trailing) {
                            Button {
                                editingTransaction = transaction
                            } label: {
                                Label("Category", systemImage: "tag")
                            }
                            .tint(.blue)
                        }
                        .swipeActions(edge: .leading, allowsFullSwipe: true) {
                            Button {
                                setTransactionCleared(
                                    transactionId: transaction.id,
                                    cleared: !transaction.cleared
                                )
                            } label: {
                                Label(
                                    transaction.cleared ? "Uncheck" : "Check",
                                    systemImage: transaction.cleared ? "xmark.circle" : "checkmark.circle"
                                )
                            }
                            .tint(transaction.cleared ? .orange : .green)
                        }
                    }
                }
            }

            if filtered.isEmpty {
                Section {
                    Text("No transactions for this month")
                        .foregroundStyle(.secondary)
                }
            }
        }
        #if os(iOS)
        .listStyle(.insetGrouped)
        #endif
    }

    private var monthTitle: String {
        guard let (year, month) = parseMonth(selectedMonth) else {
            return selectedMonth
        }
        let date = DateComponents(calendar: .current, year: year, month: month).date ?? Date()
        return Formatters.monthYear.string(from: date)
    }

    private func computeFilteredTransactions() -> [Transaction] {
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

    private func computeGrouped(_ filtered: [Transaction]) -> [(day: String, items: [Transaction])] {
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

    private func matchesActiveFilters(_ transaction: Transaction) -> Bool {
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

    private func transactionRow(_ transaction: Transaction) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(transaction.description)
                    .lineLimit(1)
                Spacer()
                Text(formatAmount(transaction.amount))
                    .monospacedDigit()
                    .foregroundStyle(amountColor(transaction.amount))
            }

            HStack {
                Text(transaction.displayCategory)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                if !transaction.accountName.isEmpty {
                    Text("\u{00B7} \(transaction.accountName)")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Spacer()
                if transaction.cleared {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.caption)
                        .foregroundStyle(.green)
                }
                if transaction.nextMonth {
                    Image(systemName: "arrow.right.circle.fill")
                        .font(.caption)
                        .foregroundStyle(.orange)
                }
            }
        }
    }

    private func summaryRow(label: String, value: String, color: Color) -> some View {
        HStack {
            Text(label)
            Spacer()
            Text(value)
                .monospacedDigit()
                .foregroundStyle(color)
        }
    }

    private func previousMonth() {
        guard let (year, month) = parseMonth(selectedMonth) else { return }
        if month <= 1 {
            selectedMonth = String(format: "%d-12", year - 1)
        } else {
            selectedMonth = String(format: "%d-%02d", year, month - 1)
        }
        loadData()
    }

    private func nextMonth() {
        guard let (year, month) = parseMonth(selectedMonth) else { return }
        if month >= 12 {
            selectedMonth = String(format: "%d-01", year + 1)
        } else {
            selectedMonth = String(format: "%d-%02d", year, month + 1)
        }
        loadData()
    }

    private func formatDayTitle(_ day: String) -> String {
        guard let date = Formatters.dayParser.date(from: day) else { return day }
        return Formatters.dayTitle.string(from: date)
    }

    // MARK: - Data Loading

    private func loadData() {
        loadTask?.cancel()
        loadTask = Task { await performLoad() }
    }

    private func performLoad() async {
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

    private func categorizeTransaction(transactionId: String, category: String) {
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
                errorMessage = error.localizedDescription
            }
        }
    }

    private func setTransactionCleared(transactionId: String, cleared: Bool) {
        Task {
            do {
                try await syncService.updateTransactionCleared(
                    transactionId: transactionId,
                    cleared: cleared
                )
                loadData()
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }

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

/// Detail view for a single transaction.
struct TransactionDetailView: View {
    let transaction: Transaction

    var body: some View {
        Form {
            Section {
                detailRow(label: "Payee", value: transaction.description)
                detailRow(label: "Date", value: String(transaction.date.prefix(10)))
                detailRow(label: "Category", value: transaction.displayCategory)
                detailRow(label: "Account", value: transaction.accountName)
            }

            Section("Amounts") {
                detailRow(label: "Amount", value: formatAmount(transaction.amount), color: amountColor(transaction.amount))
                detailRow(label: "Balance", value: formatAmount(transaction.balance), color: .primary)
                detailRow(label: "Currency", value: transaction.currency)
            }

            Section("Flags") {
                detailRow(label: "Cleared", value: transaction.cleared ? "Yes" : "No")
                detailRow(label: "Next Month", value: transaction.nextMonth ? "Yes" : "No")
            }

            Section {
                detailRow(label: "ID", value: transaction.id)
            }
        }
        .navigationTitle("Transaction")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
    }

    private func detailRow(label: String, value: String, color: Color = .secondary) -> some View {
        HStack {
            Text(label)
            Spacer()
            Text(value)
                .multilineTextAlignment(.trailing)
                .foregroundStyle(color)
        }
    }
}
