import SwiftUI

/// Lists transactions for the selected month with search and quick totals.
struct TransactionsView: View {
    @State private var viewModel: TransactionsViewModel
    let onReset: () -> Void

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
                    Button(action: viewModel.nextMonth) {
                        Image(systemName: "chevron.right")
                    }
                }
                ToolbarItem(placement: .secondaryAction) {
                    Menu {
                        Toggle(isOn: $viewModel.showOnlyUncleared) {
                            Label("Uncleared Only", systemImage: "checkmark.circle")
                        }
                        Button("Disconnect", role: .destructive, action: onReset)
                    } label: {
                        Image(systemName: "ellipsis.circle")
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

    private func formatDayTitle(_ day: String) -> String {
        guard let date = Formatters.dayParser.date(from: day) else { return day }
        return Formatters.dayTitle.string(from: date)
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
