import SwiftUI

/// Lists transactions for the selected month with search and quick totals.
///
/// Uses a paged `TabView` for swipe-based month navigation with preloading
/// of adjacent months and skeleton placeholders while loading.
struct TransactionsView: View {
    let syncService: any SyncServiceProtocol
    let onReset: () -> Void

    @State private var currentMonth: String = currentMonth()
    @State private var viewModels: [String: TransactionsViewModel] = [:]
    @State private var searchText: String = ""
    @State private var showBulkCategorySheet: Bool = false

    private var months: [String] {
        let prev = monthBefore(currentMonth) ?? currentMonth
        let next = monthAfter(currentMonth) ?? currentMonth
        return [prev, currentMonth, next]
    }

    private var activeViewModel: TransactionsViewModel? {
        viewModels[currentMonth]
    }

    var body: some View {
        NavigationStack {
            TabView(selection: $currentMonth) {
                ForEach(months, id: \.self) { month in
                    transactionsPage(for: month)
                        .tag(month)
                }
            }
            .tabViewStyle(.page(indexDisplayMode: .never))
            .navigationTitle(activeViewModel?.monthTitle ?? currentMonth)
            .toolbar {
                ToolbarItem(placement: .navigation) {
                    Button {
                        if let prev = monthBefore(currentMonth) {
                            withAnimation { currentMonth = prev }
                        }
                    } label: {
                        Image(systemName: "chevron.left")
                    }
                }
                ToolbarItem(placement: .primaryAction) {
                    HStack {
                        if activeViewModel?.isSelectMode != true {
                            Button {
                                if let next = monthAfter(currentMonth) {
                                    withAnimation { currentMonth = next }
                                }
                            } label: {
                                Image(systemName: "chevron.right")
                            }
                        }
                        Button(activeViewModel?.isSelectMode == true ? "Done" : "Edit") {
                            if let vm = activeViewModel {
                                if vm.isSelectMode {
                                    vm.exitSelectMode()
                                } else {
                                    vm.isSelectMode = true
                                }
                            }
                        }
                        Menu {
                            Toggle(isOn: Binding(
                                get: { activeViewModel?.showOnlyUncleared ?? false },
                                set: { activeViewModel?.showOnlyUncleared = $0 }
                            )) {
                                Label("Uncleared Only", systemImage: "checkmark.circle")
                            }
                            Menu {
                                Button {
                                    activeViewModel?.selectedAccount = nil
                                } label: {
                                    if activeViewModel?.selectedAccount == nil {
                                        Label("All Accounts", systemImage: "checkmark")
                                    } else {
                                        Text("All Accounts")
                                    }
                                }
                                ForEach(activeViewModel?.availableAccounts ?? [], id: \.self) { account in
                                    Button {
                                        activeViewModel?.selectedAccount = account
                                    } label: {
                                        if activeViewModel?.selectedAccount == account {
                                            Label(account, systemImage: "checkmark")
                                        } else {
                                            Text(account)
                                        }
                                    }
                                }
                            } label: {
                                Label(
                                    activeViewModel?.selectedAccount ?? "All Accounts",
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
            .searchable(text: $searchText, prompt: "Search payee, category, account")
            .onChange(of: searchText) {
                activeViewModel?.searchText = searchText
            }
            .onChange(of: currentMonth) {
                // Sync search text to new active VM
                activeViewModel?.searchText = searchText
                ensureViewModels()
            }
            .onAppear { ensureViewModels() }
            .onDisappear {
                for vm in viewModels.values { vm.cancelLoad() }
            }
            .sheet(item: editingTransactionBinding) { transaction in
                if let vm = activeViewModel {
                    TransactionCategorySheet(
                        transaction: transaction,
                        allCategories: vm.allCategories
                    ) { newCategory in
                        vm.categorizeTransaction(transactionId: transaction.id, category: newCategory)
                    }
                }
            }
            .sheet(isPresented: $showBulkCategorySheet) {
                if let vm = activeViewModel {
                    BulkCategorySheet(
                        allCategories: vm.allCategories,
                        selectedCount: vm.selectedTransactionIds.count
                    ) { newCategory in
                        vm.bulkCategorize(category: newCategory)
                    }
                }
            }
            .alert(
                "Error",
                isPresented: Binding(
                    get: { activeViewModel?.mutationError != nil },
                    set: { if !$0 { activeViewModel?.mutationError = nil } }
                )
            ) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(activeViewModel?.mutationError ?? "")
            }
        }
    }

    // MARK: - Paging Helpers

    private func ensureViewModels() {
        for month in months {
            if viewModels[month] == nil {
                let vm = TransactionsViewModel(syncService: syncService, month: month)
                viewModels[month] = vm
                vm.loadData()
            }
        }
        // Evict VMs not in current 3-page window
        let activeMonths = Set(months)
        for key in viewModels.keys where !activeMonths.contains(key) {
            viewModels[key]?.cancelLoad()
            viewModels.removeValue(forKey: key)
        }
    }

    private var editingTransactionBinding: Binding<Transaction?> {
        Binding(
            get: { activeViewModel?.editingTransaction },
            set: { activeViewModel?.editingTransaction = $0 }
        )
    }

    // MARK: - Transactions Page

    @ViewBuilder
    private func transactionsPage(for month: String) -> some View {
        if let vm = viewModels[month], !vm.isLoading {
            if let errorMessage = vm.errorMessage {
                ContentUnavailableView {
                    Label("Error", systemImage: "exclamationmark.triangle")
                } description: {
                    Text(errorMessage)
                } actions: {
                    Button("Retry") { vm.loadData() }
                }
            } else {
                transactionsList(vm: vm)
                    .refreshable { await vm.performLoad() }
            }
        } else {
            transactionsPlaceholder
        }
    }

    private func transactionsList(vm: TransactionsViewModel) -> some View {
        let filtered = vm.computeFilteredTransactions()
        let inflow = filtered.reduce(Decimal.zero) { $0 + ($1.amount > 0 ? $1.amount : 0) }
        let outflow = filtered.reduce(Decimal.zero) { $0 + ($1.amount < 0 ? $1.amount : 0) }
        let net = filtered.reduce(Decimal.zero) { $0 + $1.amount }
        let grouped = vm.computeGrouped(filtered)

        return VStack(spacing: 0) {
            List {
                if !vm.isSelectMode {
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
                            if vm.isSelectMode {
                                Button {
                                    vm.toggleSelection(transaction.id)
                                } label: {
                                    HStack {
                                        Image(systemName: vm.selectedTransactionIds.contains(transaction.id) ? "checkmark.circle.fill" : "circle")
                                            .foregroundStyle(vm.selectedTransactionIds.contains(transaction.id) ? .blue : .secondary)
                                        transactionRow(transaction)
                                    }
                                }
                                .buttonStyle(.plain)
                                .contentShape(Rectangle())
                            } else {
                                NavigationLink {
                                    TransactionDetailView(
                                        transaction: transaction,
                                        allCategories: vm.allCategories,
                                        onCategorize: { newCategory in
                                            vm.categorizeTransaction(
                                                transactionId: transaction.id,
                                                category: newCategory
                                            )
                                        },
                                        onToggleCleared: {
                                            vm.setTransactionCleared(
                                                transactionId: transaction.id,
                                                cleared: !transaction.cleared
                                            )
                                        },
                                        onToggleNextMonth: {
                                            vm.setTransactionNextMonth(
                                                transactionId: transaction.id,
                                                nextMonth: !transaction.nextMonth
                                            )
                                        },
                                        onUpdateNotes: { notes in
                                            vm.setTransactionNotes(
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
                                        vm.editingTransaction = transaction
                                    } label: {
                                        Label("Category", systemImage: "tag")
                                    }
                                    .tint(.blue)
                                }
                                .swipeActions(edge: .leading, allowsFullSwipe: true) {
                                    Button {
                                        vm.setTransactionCleared(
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

            if vm.isSelectMode && !vm.selectedTransactionIds.isEmpty {
                bulkActionBar(vm: vm)
            }
        }
    }

    // MARK: - Placeholder

    private var transactionsPlaceholder: some View {
        List {
            Section {
                ForEach(0..<4, id: \.self) { _ in
                    HStack {
                        Text("Label")
                        Spacer()
                        Text("0.00")
                            .monospacedDigit()
                    }
                }
            }
            ForEach(0..<2, id: \.self) { section in
                Section(header: Text("January 1")) {
                    ForEach(0..<3, id: \.self) { _ in
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text("Payee Name")
                                Spacer()
                                Text("-100.00")
                                    .monospacedDigit()
                            }
                            Text("Category")
                                .font(.caption)
                        }
                    }
                }
            }
        }
        #if os(iOS)
        .listStyle(.insetGrouped)
        #endif
        .redacted(reason: .placeholder)
    }

    // MARK: - Subviews

    private func bulkActionBar(vm: TransactionsViewModel) -> some View {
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
                    vm.bulkSetCleared(cleared: true)
                } label: {
                    Label("Approve", systemImage: "checkmark.circle")
                }

                Spacer()

                Button {
                    vm.bulkSetCleared(cleared: false)
                } label: {
                    Label("Unapprove", systemImage: "xmark.circle")
                }
            }
            .padding(.horizontal)
            .padding(.vertical, 10)

            Text("\(vm.selectedTransactionIds.count) selected")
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
