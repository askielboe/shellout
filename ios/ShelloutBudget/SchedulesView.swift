import SwiftUI

/// Displays scheduled transactions, recurring suggestions, and supports CRUD + matching.
struct SchedulesView: View {
    var syncService: any SyncServiceProtocol
    let onReset: () -> Void

    @State private var viewModel: SchedulesViewModel
    @State private var showEditor = false
    @State private var editingSchedule: ScheduledTransaction?
    @State private var matchingSchedule: ScheduledTransaction?

    init(syncService: any SyncServiceProtocol, onReset: @escaping () -> Void) {
        self.syncService = syncService
        self.onReset = onReset
        self._viewModel = State(initialValue: SchedulesViewModel(syncService: syncService))
    }

    var body: some View {
        NavigationStack {
            List {
                schedulesSection
                if !viewModel.suggestions.isEmpty {
                    suggestionsSection
                }
            }
            .navigationTitle("Schedules")
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Button {
                        editingSchedule = nil
                        showEditor = true
                    } label: {
                        Image(systemName: "plus")
                    }
                }
            }
            .refreshable { await viewModel.performLoad() }
            .task { viewModel.loadData() }
            .alert("Error", isPresented: alertBinding) {
                Button("OK") { viewModel.mutationError = nil }
            } message: {
                Text(viewModel.mutationError ?? "")
            }
            .sheet(isPresented: $showEditor) {
                ScheduleEditorSheet(
                    schedule: editingSchedule,
                    onSave: { schedule in
                        if editingSchedule != nil {
                            viewModel.updateSchedule(schedule)
                        } else {
                            viewModel.createSchedule(schedule)
                        }
                    }
                )
            }
            .sheet(item: $matchingSchedule) { schedule in
                TransactionMatchSheet(
                    schedule: schedule,
                    candidates: viewModel.candidateTransactions(for: schedule),
                    onMatch: { transactionId in
                        viewModel.matchTransaction(
                            scheduleId: schedule.id,
                            transactionId: transactionId
                        )
                    }
                )
            }
            .overlay {
                if let error = viewModel.errorMessage, viewModel.schedules.isEmpty {
                    ContentUnavailableView {
                        Label("Unable to Load", systemImage: "exclamationmark.triangle")
                    } description: {
                        Text(error)
                    } actions: {
                        Button("Retry") { viewModel.loadData() }
                    }
                }
            }
        }
    }

    // MARK: - Sections

    private var schedulesSection: some View {
        Section {
            ForEach(viewModel.schedules) { schedule in
                ScheduleRow(schedule: schedule)
                    .contentShape(Rectangle())
                    .onTapGesture {
                        editingSchedule = schedule
                        showEditor = true
                    }
                    .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                        Button(role: .destructive) {
                            viewModel.deleteSchedule(id: schedule.id)
                        } label: {
                            Label("Delete", systemImage: "trash")
                        }
                    }
                    .swipeActions(edge: .leading) {
                        Button {
                            matchingSchedule = schedule
                        } label: {
                            Label("Match", systemImage: "link")
                        }
                        .tint(.blue)
                    }
            }

            if !viewModel.schedules.isEmpty {
                HStack {
                    Text("Monthly Total")
                        .font(.subheadline)
                        .fontWeight(.semibold)
                    Spacer()
                    Text(formatAmount(viewModel.monthlyTotal))
                        .font(.subheadline.monospacedDigit())
                        .fontWeight(.semibold)
                        .foregroundStyle(amountColor(viewModel.monthlyTotal))
                }
                .listRowBackground(Color(.systemGroupedBackground))
            }
        } header: {
            Text("Schedules")
        }
    }

    private var suggestionsSection: some View {
        Section {
            ForEach(viewModel.suggestions) { suggestion in
                SuggestionRow(suggestion: suggestion)
                    .contentShape(Rectangle())
                    .onTapGesture {
                        viewModel.acceptSuggestion(suggestion)
                    }
                    .swipeActions(edge: .trailing) {
                        Button {
                            viewModel.ignoreSuggestion(id: suggestion.id)
                        } label: {
                            Label("Ignore", systemImage: "eye.slash")
                        }
                        .tint(.orange)
                    }
            }
        } header: {
            Text("Suggestions")
        } footer: {
            Text("Tap to create schedule, swipe to ignore")
        }
    }

    private var alertBinding: Binding<Bool> {
        Binding(
            get: { viewModel.mutationError != nil },
            set: { if !$0 { viewModel.mutationError = nil } }
        )
    }
}

// MARK: - Schedule Row

private struct ScheduleRow: View {
    let schedule: ScheduledTransaction

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(schedule.description)
                    .font(.body)
                    .lineLimit(1)
                Spacer()
                Text(formatAmount(schedule.amount))
                    .font(.body.monospacedDigit())
                    .foregroundStyle(amountColor(schedule.amount))
            }

            HStack {
                Text(schedule.category)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Spacer()
                Text(schedule.recurrence.displayText)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Text("·")
                    .font(.caption)
                    .foregroundStyle(.tertiary)
                Text(formattedNextDate(schedule.nextDate))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.vertical, 2)
    }
}

// MARK: - Suggestion Row

private struct SuggestionRow: View {
    let suggestion: RecurringSuggestion

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(suggestion.description)
                    .font(.body)
                    .lineLimit(1)
                Spacer()
                Text(formatAmount(suggestion.meanAmount))
                    .font(.body.monospacedDigit())
                    .foregroundStyle(amountColor(suggestion.meanAmount))
            }

            HStack {
                Text(suggestion.category)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Spacer()
                Text(suggestion.recurrence.displayText)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Text("·")
                    .font(.caption)
                    .foregroundStyle(.tertiary)
                Text("\(suggestion.confidence)% match")
                    .font(.caption)
                    .foregroundStyle(.green)
            }
        }
        .padding(.vertical, 2)
    }
}

// MARK: - Schedule Editor Sheet

private struct ScheduleEditorSheet: View {
    let schedule: ScheduledTransaction?
    let onSave: (ScheduledTransaction) -> Void

    @Environment(\.dismiss) private var dismiss

    @State private var payee: String = ""
    @State private var category: String = ""
    @State private var amountText: String = ""
    @State private var currency: String = "DKK"
    @State private var selectedRecurrence: RecurrenceOption = .monthly
    @State private var monthlyDay: Int = 1
    @State private var nextDate: Date = Date()

    init(schedule: ScheduledTransaction?, onSave: @escaping (ScheduledTransaction) -> Void) {
        self.schedule = schedule
        self.onSave = onSave
    }

    var body: some View {
        NavigationStack {
            Form {
                Section("Details") {
                    TextField("Payee", text: $payee)
                    TextField("Category", text: $category)
                    TextField("Amount", text: $amountText)
                        #if os(iOS)
                        .keyboardType(.decimalPad)
                        #endif
                    TextField("Currency", text: $currency)
                }

                Section("Schedule") {
                    Picker("Recurrence", selection: $selectedRecurrence) {
                        ForEach(RecurrenceOption.allCases) { option in
                            Text(option.displayText).tag(option)
                        }
                    }

                    if selectedRecurrence == .monthly {
                        Picker("Day of Month", selection: $monthlyDay) {
                            ForEach(1...31, id: \.self) { day in
                                Text("\(day)").tag(day)
                            }
                        }
                    }

                    DatePicker("Next Date", selection: $nextDate, displayedComponents: .date)
                }
            }
            .navigationTitle(schedule == nil ? "New Schedule" : "Edit Schedule")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        save()
                        dismiss()
                    }
                    .disabled(payee.isEmpty || category.isEmpty || amountText.isEmpty)
                }
            }
            .onAppear { populateFields() }
        }
    }

    private func populateFields() {
        guard let schedule else { return }
        payee = schedule.description
        category = schedule.category
        amountText = "\(schedule.amount)"
        currency = schedule.currency
        monthlyDay = {
            if case .monthly(let day) = schedule.recurrence { return day }
            return 1
        }()
        selectedRecurrence = RecurrenceOption.from(schedule.recurrence)
        nextDate = Formatters.dayParser.date(from: schedule.nextDate) ?? Date()
    }

    private func save() {
        guard let amount = Decimal(string: amountText) else { return }
        let recurrence = selectedRecurrence.toRecurrence(monthlyDay: monthlyDay)
        let dateStr = Formatters.dayParser.string(from: nextDate)

        let result = ScheduledTransaction(
            id: schedule?.id ?? UUID().uuidString,
            description: payee.trimmingCharacters(in: .whitespacesAndNewlines),
            category: category.trimmingCharacters(in: .whitespacesAndNewlines),
            amount: amount,
            currency: currency,
            recurrence: recurrence,
            nextDate: dateStr,
            createdAt: schedule?.createdAt ?? Formatters.dayParser.string(from: Date())
        )
        onSave(result)
    }
}

/// Picker-friendly recurrence options (without associated values).
private enum RecurrenceOption: String, CaseIterable, Identifiable {
    case once, weekly, biweekly, monthly, monthlyLast, bimonthly, quarterly, semiannual, yearly

    var id: String { rawValue }

    var displayText: String {
        switch self {
        case .once: return "Once"
        case .weekly: return "Weekly"
        case .biweekly: return "Every 2 weeks"
        case .monthly: return "Monthly"
        case .monthlyLast: return "Monthly (last)"
        case .bimonthly: return "Every 2 months"
        case .quarterly: return "Every 3 months"
        case .semiannual: return "Every 6 months"
        case .yearly: return "Yearly"
        }
    }

    static func from(_ recurrence: Recurrence) -> RecurrenceOption {
        switch recurrence {
        case .once: return .once
        case .weekly: return .weekly
        case .biweekly: return .biweekly
        case .monthly: return .monthly
        case .monthlyLast: return .monthlyLast
        case .bimonthly: return .bimonthly
        case .quarterly: return .quarterly
        case .semiannual: return .semiannual
        case .yearly: return .yearly
        }
    }

    func toRecurrence(monthlyDay: Int) -> Recurrence {
        switch self {
        case .once: return .once
        case .weekly: return .weekly
        case .biweekly: return .biweekly
        case .monthly: return .monthly(day: monthlyDay)
        case .monthlyLast: return .monthlyLast
        case .bimonthly: return .bimonthly
        case .quarterly: return .quarterly
        case .semiannual: return .semiannual
        case .yearly: return .yearly
        }
    }
}

// MARK: - Transaction Match Sheet

private struct TransactionMatchSheet: View {
    let schedule: ScheduledTransaction
    let candidates: [Transaction]
    let onMatch: (String) -> Void

    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                if candidates.isEmpty {
                    ContentUnavailableView(
                        "No Candidates",
                        systemImage: "magnifyingglass",
                        description: Text("No unmatched transactions within ±30% of \(formatAmount(schedule.amount))")
                    )
                } else {
                    ForEach(candidates) { tx in
                        Button {
                            onMatch(tx.id)
                            dismiss()
                        } label: {
                            VStack(alignment: .leading, spacing: 4) {
                                HStack {
                                    Text(tx.description)
                                        .font(.body)
                                        .lineLimit(1)
                                    Spacer()
                                    Text(formatAmount(tx.amount))
                                        .font(.body.monospacedDigit())
                                        .foregroundStyle(amountColor(tx.amount))
                                }
                                HStack {
                                    Text(tx.date)
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                    Spacer()
                                    Text(tx.accountName)
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            .navigationTitle("Match Transaction")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
            }
        }
    }
}

// MARK: - Helpers

private func formattedNextDate(_ dateStr: String) -> String {
    guard let date = Formatters.dayParser.date(from: dateStr) else { return dateStr }
    return Formatters.dayTitle.string(from: date)
}
