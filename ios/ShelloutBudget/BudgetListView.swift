import SwiftUI

/// Displays budget categories grouped by headers, showing Available amounts.
struct BudgetListView: View {
    @State private var viewModel: BudgetListViewModel
    let onReset: () -> Void

    init(syncService: any SyncServiceProtocol, onReset: @escaping () -> Void) {
        _viewModel = State(initialValue: BudgetListViewModel(syncService: syncService))
        self.onReset = onReset
    }

    var body: some View {
        NavigationStack {
            Group {
                if let errorMessage = viewModel.errorMessage {
                    ContentUnavailableView {
                        Label("Error", systemImage: "exclamationmark.triangle")
                    } description: {
                        Text(errorMessage)
                    } actions: {
                        Button("Retry") { viewModel.loadData() }
                    }
                } else {
                    budgetList
                }
            }
            .navigationTitle(viewModel.monthTitle)
            .toolbar {
                ToolbarItem(placement: .navigation) {
                    Button(action: viewModel.previousMonth) {
                        Image(systemName: "chevron.left")
                    }
                }
                ToolbarItem(placement: .primaryAction) {
                    Button(action: viewModel.nextMonth) {
                        Image(systemName: "chevron.right")
                    }
                }
                ToolbarItem(placement: .secondaryAction) {
                    Button("Disconnect", action: onReset)
                }
            }
            .refreshable { await viewModel.performLoad() }
            .onAppear { viewModel.loadData() }
            .onDisappear { viewModel.cancelLoad() }
            .sheet(item: $viewModel.editingCategory) { (category: String) in
                BudgetEditorSheet(
                    category: category,
                    month: viewModel.selectedMonth,
                    currentBudget: viewModel.budgetForCategory(category),
                    initialText: viewModel.editBudgetText,
                    assistiveOptions: $viewModel.editAssistiveOptions,
                    onSave: { amount in viewModel.saveBudget(category: category, amount: amount) },
                    onDelete: { viewModel.deleteBudget(category: category) }
                )
            }
            .alert(
                "Error",
                isPresented: Binding(
                    get: { viewModel.mutationError != nil },
                    set: { if !$0 { viewModel.mutationError = nil } }
                )
            ) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(viewModel.mutationError ?? "")
            }
        }
    }

    // MARK: - Budget List

    private var budgetList: some View {
        List {
            if !viewModel.categorySums.isEmpty {
                Section {
                    statsRow("Income", value: viewModel.totalIncome, color: .green)
                    statsRow("Activity", value: viewModel.totalActivity)
                    if viewModel.hasBudgets {
                        statsRow("Budgeted", value: viewModel.totalBudget)
                        statsRow("To Assign", value: viewModel.budgetDiff)
                    }
                    statsRow("Available", value: viewModel.totalAvailable)
                }
            }

            ForEach(viewModel.sections, id: \.header) { section in
                Section(header: Text(section.header)) {
                    ForEach(section.items, id: \.category) { item in
                        NavigationLink {
                            CategoryTransactionsView(
                                category: item.category,
                                month: viewModel.selectedMonth,
                                transactions: viewModel.transactionsForCategory(item.category),
                                sum: item,
                                isInflow: viewModel.inflowCategories.contains(item.category),
                                allCategories: viewModel.allCategories,
                                onCategorizeTransaction: { transactionId, newCategory in
                                    viewModel.categorizeTransaction(transactionId: transactionId, category: newCategory)
                                },
                                onSetTransactionCleared: { transactionId, cleared in
                                    viewModel.setTransactionCleared(transactionId: transactionId, cleared: cleared)
                                },
                                onBulkCategorize: { category in
                                    viewModel.bulkCategorize(category: category)
                                },
                                onBulkSetCleared: { cleared in
                                    viewModel.bulkSetCleared(cleared: cleared)
                                },
                                selectedTransactionIds: $viewModel.selectedTransactionIds,
                                isSelectMode: $viewModel.isSelectMode,
                                onEditBudget: viewModel.inflowCategories.contains(item.category) ? nil : {
                                    viewModel.beginEditBudget(category: item.category)
                                }
                            )
                        } label: {
                            categoryRow(item)
                        }
                        .swipeActions(edge: .trailing) {
                            if !viewModel.inflowCategories.contains(item.category) {
                                Button {
                                    viewModel.beginEditBudget(item)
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

    private func statsRow(_ label: String, value: Decimal, color: Color? = nil) -> some View {
        HStack {
            Text(label)
                .foregroundStyle(.secondary)
            Spacer()
            Text(formatAmount(value))
                .monospacedDigit()
                .foregroundStyle(color ?? amountColor(value))
        }
    }

    private func categoryRow(_ sum: CategorySum) -> some View {
        let isInflow = viewModel.inflowCategories.contains(sum.category)
        let isIgnored = viewModel.ignoredCategories.contains(sum.category)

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
}

// MARK: - Transaction Category Sheet

/// Sheet for assigning a category to a transaction.
struct TransactionCategorySheet: View {
    let transaction: Transaction
    let allCategories: [String]
    let onSave: (String) -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var categoryText: String = ""
    @FocusState private var isFocused: Bool

    var body: some View {
        NavigationStack {
            List {
                Section("Transaction") {
                    detailRow(label: "Payee", value: transaction.description)
                    detailRow(label: "Date", value: String(transaction.date.prefix(10)))
                    detailRow(label: "Amount", value: formatAmount(transaction.amount))
                }

                Section {
                    HStack {
                        TextField("Category", text: $categoryText)
                            .autocorrectionDisabled()
                            #if os(iOS)
                            .textInputAutocapitalization(.words)
                            #endif
                            .focused($isFocused)

                        if !categoryText.isEmpty {
                            Button {
                                categoryText = ""
                            } label: {
                                Image(systemName: "xmark.circle.fill")
                                    .foregroundStyle(.secondary)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                } header: {
                    Text("Category")
                } footer: {
                    Text("Type a new name or choose an existing category.")
                }

                if !filteredCategories.isEmpty {
                    Section("Existing") {
                        ForEach(filteredCategories, id: \.self) { name in
                            Button {
                                categoryText = name
                            } label: {
                                Text(name)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
            .navigationTitle("Set Category")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        onSave(trimmedCategoryText)
                        dismiss()
                    }
                    .disabled(trimmedCategoryText.isEmpty)
                }
            }
            .onAppear {
                categoryText = transaction.displayCategory
                isFocused = true
            }
        }
        .presentationDetents([.medium, .large])
    }

    private var trimmedCategoryText: String {
        categoryText.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var filteredCategories: [String] {
        let current = transaction.displayCategory.trimmingCharacters(in: .whitespacesAndNewlines)
        let normalized = Set(
            allCategories
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty && $0 != current }
        )

        let sorted = normalized.sorted {
            $0.localizedCaseInsensitiveCompare($1) == .orderedAscending
        }

        let query = trimmedCategoryText
        if query.isEmpty {
            return Array(sorted.prefix(40))
        }

        return Array(
            sorted
                .filter { $0.localizedCaseInsensitiveContains(query) }
                .prefix(40)
        )
    }

    private func detailRow(label: String, value: String) -> some View {
        HStack {
            Text(label)
            Spacer()
            Text(value)
                .multilineTextAlignment(.trailing)
                .foregroundStyle(.secondary)
        }
    }
}

// MARK: - Budget Editor Sheet

/// Sheet for editing a category's budget amount.
struct BudgetEditorSheet: View {
    let category: String
    let month: String
    let currentBudget: Decimal?
    let initialText: String
    @Binding var assistiveOptions: BudgetAssistiveOptions
    let onSave: (Decimal) -> Void
    let onDelete: () -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var amountText: String = ""
    @FocusState private var isFocused: Bool

    var body: some View {
        NavigationStack {
            Form {
                Section("Assistive") {
                    assistiveButton(label: "Needed", amount: assistiveOptions.needed)
                    if assistiveOptions.lastMonthLoaded {
                        assistiveButton(label: "Last month", amount: assistiveOptions.lastMonth)
                    } else {
                        HStack {
                            Text("Last month")
                            Spacer()
                            ProgressView()
                        }
                    }
                    assistiveButton(label: "Avg (12mo)", amount: assistiveOptions.avg12Months)
                }

                Section {
                    TextField("Amount", text: $amountText)
                        #if os(iOS)
                        .keyboardType(.decimalPad)
                        #endif
                        .focused($isFocused)
                } header: {
                    Text("Manual budget for \(category)")
                } footer: {
                    Text("Use +/\u{2212} prefix for relative changes (for example, +100 or -50).")
                }

                Section {
                    Button("Clear", role: .destructive) {
                        onDelete()
                        dismiss()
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
                        if let amount = resolvedManualAmount {
                            onSave(amount)
                        }
                        dismiss()
                    }
                    .disabled(resolvedManualAmount == nil)
                }
            }
            .onAppear {
                amountText = initialText
                isFocused = true
            }
        }
        .presentationDetents([.medium])
    }

    private var resolvedManualAmount: Decimal? {
        resolveManualAmount(amountText, currentBudget: currentBudget ?? Decimal.zero)
    }

    private func assistiveButton(label: String, amount: Decimal) -> some View {
        Button {
            onSave(amount)
            dismiss()
        } label: {
            HStack {
                Text(label)
                Spacer()
                Text(formatAmount(amount))
                    .monospacedDigit()
            }
            .contentShape(Rectangle())
        }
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
    let allCategories: [String]
    let onCategorizeTransaction: (String, String) -> Void
    let onSetTransactionCleared: (String, Bool) -> Void
    let onBulkCategorize: (String) -> Void
    let onBulkSetCleared: (Bool) -> Void
    @Binding var selectedTransactionIds: Set<String>
    @Binding var isSelectMode: Bool
    let onEditBudget: (() -> Void)?

    @State private var editingTransaction: Transaction?
    @State private var showBulkCategorySheet: Bool = false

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
                    Button {
                        onEditBudget?()
                    } label: {
                        HStack {
                            Text("Budget")
                            Spacer()
                            Text(formatAmount(sum.budget ?? Decimal.zero))
                                .monospacedDigit()
                                .foregroundStyle(.primary)
                            Image(systemName: "chevron.right")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .disabled(onEditBudget == nil)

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
                    ForEach(transactions) { t in
                        if isSelectMode {
                            Button {
                                toggleSelection(t.id)
                            } label: {
                                HStack {
                                    Image(systemName: selectedTransactionIds.contains(t.id) ? "checkmark.circle.fill" : "circle")
                                        .foregroundStyle(selectedTransactionIds.contains(t.id) ? .blue : .secondary)
                                    transactionRow(t)
                                }
                            }
                            .buttonStyle(.plain)
                            .contentShape(Rectangle())
                        } else {
                            Button {
                                editingTransaction = t
                            } label: {
                                transactionRow(t)
                            }
                            .buttonStyle(.plain)
                            .contentShape(Rectangle())
                            .swipeActions(edge: .trailing) {
                                Button {
                                    editingTransaction = t
                                } label: {
                                    Label("Category", systemImage: "tag")
                                }
                                .tint(.blue)
                            }
                            .swipeActions(edge: .leading, allowsFullSwipe: true) {
                                Button {
                                    onSetTransactionCleared(t.id, !t.cleared)
                                } label: {
                                    Label(
                                        t.cleared ? "Uncheck" : "Check",
                                        systemImage: t.cleared ? "xmark.circle" : "checkmark.circle"
                                    )
                                }
                                .tint(t.cleared ? .orange : .green)
                            }
                        }
                    }
                }
            }
        }
        .sheet(item: $editingTransaction) { transaction in
            TransactionCategorySheet(
                transaction: transaction,
                allCategories: allCategories
            ) { newCategory in
                onCategorizeTransaction(transaction.id, newCategory)
            }
        }
        .sheet(isPresented: $showBulkCategorySheet) {
            BulkCategorySheet(
                allCategories: allCategories,
                selectedCount: selectedTransactionIds.count
            ) { newCategory in
                onBulkCategorize(newCategory)
            }
        }
        .navigationTitle(category)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                if !transactions.isEmpty {
                    Button(isSelectMode ? "Done" : "Edit") {
                        if isSelectMode {
                            isSelectMode = false
                            selectedTransactionIds.removeAll()
                        } else {
                            isSelectMode = true
                        }
                    }
                }
            }
        }
        .safeAreaInset(edge: .bottom) {
            if isSelectMode && !selectedTransactionIds.isEmpty {
                bulkActionBar
            }
        }
        .onChange(of: isSelectMode) { _, newValue in
            if !newValue {
                selectedTransactionIds.removeAll()
            }
        }
    }

    private var bulkActionBar: some View {
        VStack(spacing: 0) {
            Divider()
            HStack {
                Button {
                    showBulkCategorySheet = true
                } label: {
                    Label("Categorize", systemImage: "tag")
                }

                Spacer()

                Button {
                    onBulkSetCleared(true)
                } label: {
                    Label("Approve", systemImage: "checkmark.circle")
                }

                Spacer()

                Button {
                    onBulkSetCleared(false)
                } label: {
                    Label("Unapprove", systemImage: "xmark.circle")
                }
            }
            .padding(.horizontal)
            .padding(.vertical, 10)

            Text("\(selectedTransactionIds.count) selected")
                .font(.caption)
                .foregroundStyle(.secondary)
                .padding(.bottom, 4)
        }
        .background(.bar)
    }

    private func toggleSelection(_ id: String) {
        if selectedTransactionIds.contains(id) {
            selectedTransactionIds.remove(id)
        } else {
            selectedTransactionIds.insert(id)
        }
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
                Text(String(t.date.prefix(10)))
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
                if t.notes != nil {
                    Image(systemName: "note.text")
                        .font(.caption)
                        .foregroundStyle(.cyan)
                }
            }
        }
    }
}

// MARK: - Bulk Category Sheet

/// Sheet for choosing a category when bulk-categorizing selected transactions.
struct BulkCategorySheet: View {
    let allCategories: [String]
    let selectedCount: Int
    let onSave: (String) -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var categoryText: String = ""
    @FocusState private var isFocused: Bool

    var body: some View {
        NavigationStack {
            List {
                Section {
                    HStack {
                        TextField("Category", text: $categoryText)
                            .autocorrectionDisabled()
                            #if os(iOS)
                            .textInputAutocapitalization(.words)
                            #endif
                            .focused($isFocused)

                        if !categoryText.isEmpty {
                            Button {
                                categoryText = ""
                            } label: {
                                Image(systemName: "xmark.circle.fill")
                                    .foregroundStyle(.secondary)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                } header: {
                    Text("Category for \(selectedCount) transaction(s)")
                }

                if !filteredCategories.isEmpty {
                    Section("Existing") {
                        ForEach(filteredCategories, id: \.self) { name in
                            Button {
                                categoryText = name
                            } label: {
                                Text(name)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
            .navigationTitle("Set Category")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        onSave(trimmedCategoryText)
                        dismiss()
                    }
                    .disabled(trimmedCategoryText.isEmpty)
                }
            }
            .onAppear {
                isFocused = true
            }
        }
        .presentationDetents([.medium, .large])
    }

    private var trimmedCategoryText: String {
        categoryText.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var filteredCategories: [String] {
        let sorted = allCategories.sorted {
            $0.localizedCaseInsensitiveCompare($1) == .orderedAscending
        }

        let query = trimmedCategoryText
        if query.isEmpty {
            return Array(sorted.prefix(40))
        }

        return Array(
            sorted
                .filter { $0.localizedCaseInsensitiveContains(query) }
                .prefix(40)
        )
    }
}
