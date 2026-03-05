import SwiftUI

/// Lists transactions for the selected month with search and quick totals.
struct TransactionsView: View {
    @State private var viewModel: TransactionsViewModel
    let onReset: () -> Void

    @State private var showBulkCategorySheet: Bool = false

    init(syncService: any SyncServiceProtocol, onReset: @escaping () -> Void) {
        _viewModel = State(initialValue: TransactionsViewModel(syncService: syncService))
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
                    transactionsList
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
                    HStack {
                        if !viewModel.isSelectMode {
                            Button(action: viewModel.nextMonth) {
                                Image(systemName: "chevron.right")
                            }
                        }
                        Button(viewModel.isSelectMode ? "Done" : "Edit") {
                            if viewModel.isSelectMode {
                                viewModel.exitSelectMode()
                            } else {
                                viewModel.isSelectMode = true
                            }
                        }
                        Menu {
                            Toggle(isOn: $viewModel.showOnlyUncleared) {
                                Label("Uncleared Only", systemImage: "checkmark.circle")
                            }
                            Menu {
                                Button {
                                    viewModel.selectedAccount = nil
                                } label: {
                                    if viewModel.selectedAccount == nil {
                                        Label("All Accounts", systemImage: "checkmark")
                                    } else {
                                        Text("All Accounts")
                                    }
                                }
                                ForEach(viewModel.availableAccounts, id: \.self) { account in
                                    Button {
                                        viewModel.selectedAccount = account
                                    } label: {
                                        if viewModel.selectedAccount == account {
                                            Label(account, systemImage: "checkmark")
                                        } else {
                                            Text(account)
                                        }
                                    }
                                }
                            } label: {
                                Label(
                                    viewModel.selectedAccount ?? "All Accounts",
                                    systemImage: "building.columns"
                                )
                            }
                            Button("Disconnect", role: .destructive, action: onReset)
                        } label: {
                            Image(systemName: "ellipsis.circle")
                        }
                    }
                }
            }
            .searchable(text: $viewModel.searchText, prompt: "Search payee, category, account")
            .sheet(item: $viewModel.editingTransaction) { transaction in
                TransactionCategorySheet(
                    transaction: transaction,
                    allCategories: viewModel.allCategories
                ) { newCategory in
                    viewModel.categorizeTransaction(transactionId: transaction.id, category: newCategory)
                }
            }
            .sheet(isPresented: $showBulkCategorySheet) {
                BulkCategorySheet(
                    allCategories: viewModel.allCategories,
                    selectedCount: viewModel.selectedTransactionIds.count
                ) { newCategory in
                    viewModel.bulkCategorize(category: newCategory)
                }
            }
            .refreshable { await viewModel.performLoad() }
            .onAppear { viewModel.loadData() }
            .onDisappear { viewModel.cancelLoad() }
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

    private var transactionsList: some View {
        let filtered = viewModel.computeFilteredTransactions()
        let inflow = filtered.reduce(Decimal.zero) { $0 + ($1.amount > 0 ? $1.amount : 0) }
        let outflow = filtered.reduce(Decimal.zero) { $0 + ($1.amount < 0 ? $1.amount : 0) }
        let net = filtered.reduce(Decimal.zero) { $0 + $1.amount }
        let grouped = viewModel.computeGrouped(filtered)

        return VStack(spacing: 0) {
            List {
                if !viewModel.isSelectMode {
                    Section {
                        summaryRow(label: "Transactions", value: "\(filtered.count)", color: .primary)
                        summaryRow(label: "Inflow", value: formatAmount(inflow), color: amountColor(inflow))
                        summaryRow(label: "Outflow", value: formatAmount(outflow), color: amountColor(outflow))
                        summaryRow(label: "Net", value: formatAmount(net), color: amountColor(net))
                    }
                }

                ForEach(grouped, id: \.day) { group in
                    Section(header: Text(formatDayTitle(group.day))) {
                        ForEach(group.items, id: \.id) { transaction in
                            if viewModel.isSelectMode {
                                Button {
                                    viewModel.toggleSelection(transaction.id)
                                } label: {
                                    HStack {
                                        Image(systemName: viewModel.selectedTransactionIds.contains(transaction.id) ? "checkmark.circle.fill" : "circle")
                                            .foregroundStyle(viewModel.selectedTransactionIds.contains(transaction.id) ? .blue : .secondary)
                                        transactionRow(transaction)
                                    }
                                }
                                .buttonStyle(.plain)
                                .contentShape(Rectangle())
                            } else {
                                NavigationLink {
                                    TransactionDetailView(
                                        transaction: transaction,
                                        allCategories: viewModel.allCategories,
                                        onCategorize: { newCategory in
                                            viewModel.categorizeTransaction(
                                                transactionId: transaction.id,
                                                category: newCategory
                                            )
                                        },
                                        onToggleCleared: {
                                            viewModel.setTransactionCleared(
                                                transactionId: transaction.id,
                                                cleared: !transaction.cleared
                                            )
                                        },
                                        onToggleNextMonth: {
                                            viewModel.setTransactionNextMonth(
                                                transactionId: transaction.id,
                                                nextMonth: !transaction.nextMonth
                                            )
                                        },
                                        onUpdateNotes: { notes in
                                            viewModel.setTransactionNotes(
                                                transactionId: transaction.id,
                                                notes: notes
                                            )
                                        }
                                    )
                                } label: {
                                    transactionRow(transaction)
                                }
                                .swipeActions(edge: .trailing) {
                                    Button {
                                        viewModel.editingTransaction = transaction
                                    } label: {
                                        Label("Category", systemImage: "tag")
                                    }
                                    .tint(.blue)
                                }
                                .swipeActions(edge: .leading, allowsFullSwipe: true) {
                                    Button {
                                        viewModel.setTransactionCleared(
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

            if viewModel.isSelectMode && !viewModel.selectedTransactionIds.isEmpty {
                bulkActionBar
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
                    viewModel.bulkSetCleared(cleared: true)
                } label: {
                    Label("Approve", systemImage: "checkmark.circle")
                }

                Spacer()

                Button {
                    viewModel.bulkSetCleared(cleared: false)
                } label: {
                    Label("Unapprove", systemImage: "xmark.circle")
                }
            }
            .padding(.horizontal)
            .padding(.vertical, 10)

            Text("\(viewModel.selectedTransactionIds.count) selected")
                .font(.caption)
                .foregroundStyle(.secondary)
                .padding(.bottom, 4)
        }
        .background(.bar)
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
                if transaction.notes != nil {
                    Image(systemName: "note.text")
                        .font(.caption)
                        .foregroundStyle(.cyan)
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

    private func formatDayTitle(_ day: String) -> String {
        guard let date = Formatters.dayParser.date(from: day) else { return day }
        return Formatters.dayTitle.string(from: date)
    }
}

/// Detail view for a single transaction.
struct TransactionDetailView: View {
    @State private var transaction: Transaction
    let allCategories: [String]
    let onCategorize: (String) -> Void
    let onToggleCleared: () -> Void
    let onToggleNextMonth: () -> Void
    var onUpdateNotes: ((String?) -> Void)?

    @State private var showCategorySheet = false
    @State private var showNotesSheet = false
    @State private var notesText: String = ""

    init(
        transaction: Transaction,
        allCategories: [String],
        onCategorize: @escaping (String) -> Void,
        onToggleCleared: @escaping () -> Void,
        onToggleNextMonth: @escaping () -> Void
    ) {
        _transaction = State(initialValue: transaction)
        self.allCategories = allCategories
        self.onCategorize = onCategorize
        self.onToggleCleared = onToggleCleared
        self.onToggleNextMonth = onToggleNextMonth
    }

    var body: some View {
        Form {
            Section {
                detailRow(label: "Payee", value: transaction.description)
                detailRow(label: "Date", value: String(transaction.date.prefix(10)))
                Button {
                    showCategorySheet = true
                } label: {
                    HStack {
                        Text("Category")
                            .foregroundStyle(.primary)
                        Spacer()
                        Text(transaction.displayCategory)
                            .foregroundStyle(.secondary)
                        Image(systemName: "chevron.right")
                            .font(.caption)
                            .foregroundStyle(.tertiary)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                detailRow(label: "Account", value: transaction.accountName)
            }

            Section("Amounts") {
                detailRow(label: "Amount", value: formatAmount(transaction.amount), color: amountColor(transaction.amount))
                detailRow(label: "Balance", value: formatAmount(transaction.balance), color: .primary)
                detailRow(label: "Currency", value: transaction.currency)
            }

            Section("Notes") {
                if let notes = transaction.notes, !notes.isEmpty {
                    Text(notes)
                        .foregroundStyle(.primary)
                }
                Button {
                    notesText = transaction.notes ?? ""
                    showNotesSheet = true
                } label: {
                    Label(
                        transaction.notes != nil ? "Edit Note" : "Add Note",
                        systemImage: "note.text"
                    )
                }
            }

            Section("Flags") {
                Toggle("Cleared", isOn: Binding(
                    get: { transaction.cleared },
                    set: { _ in
                        transaction = transaction.withCleared(!transaction.cleared)
                        onToggleCleared()
                    }
                ))

                Toggle("Next Month", isOn: Binding(
                    get: { transaction.nextMonth },
                    set: { _ in
                        transaction = transaction.withNextMonth(!transaction.nextMonth)
                        onToggleNextMonth()
                    }
                ))
            }

            Section {
                detailRow(label: "ID", value: transaction.id)
            }
        }
        .navigationTitle("Transaction")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .sheet(isPresented: $showCategorySheet) {
            TransactionCategorySheet(
                transaction: transaction,
                allCategories: allCategories
            ) { newCategory in
                transaction = transaction.withUserCategory(newCategory)
                onCategorize(newCategory)
            }
        }
        .sheet(isPresented: $showNotesSheet) {
            NavigationStack {
                Form {
                    TextField("Note", text: $notesText, axis: .vertical)
                        .lineLimit(5...10)
                        .onChange(of: notesText) { _, newValue in
                            if newValue.count > 500 {
                                notesText = String(newValue.prefix(500))
                            }
                        }
                }
                .navigationTitle("Edit Note")
                #if os(iOS)
                .navigationBarTitleDisplayMode(.inline)
                #endif
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Cancel") { showNotesSheet = false }
                    }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Save") {
                            let trimmed = notesText.trimmingCharacters(in: .whitespacesAndNewlines)
                            onUpdateNotes?(trimmed.isEmpty ? nil : trimmed)
                            showNotesSheet = false
                        }
                    }
                }
            }
            .presentationDetents([.medium])
        }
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
