import Foundation

/// Manages state and business logic for the schedules view.
@MainActor
@Observable
final class SchedulesViewModel {
    // MARK: - Public State

    var schedules: [ScheduledTransaction] = []
    var suggestions: [RecurringSuggestion] = []
    var matchedTransactionIds: Set<String> = []
    var transactions: [Transaction] = []
    var errorMessage: String?
    var mutationError: String?
    var isLoading = false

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
        isLoading = true
        defer { isLoading = false }

        do {
            async let schedulesResult = syncService.fetchSchedules()
            async let suggestionsResult = syncService.fetchSuggestions()
            async let matchedResult = syncService.fetchMatchedTransactionIds()
            async let budgetResult = syncService.fetchBudgetViewData(month: currentMonth())

            let (s, sg, m, b) = try await (schedulesResult, suggestionsResult, matchedResult, budgetResult)
            guard !Task.isCancelled else { return }

            schedules = s
            suggestions = sg.suggestions
            matchedTransactionIds = m
            transactions = b.transactions
            errorMessage = nil
        } catch {
            guard !Task.isCancelled else { return }
            errorMessage = error.localizedDescription
        }
    }

    // MARK: - Computed

    /// Monthly total: sum of each schedule's amount weighted by its occurrences per month.
    var monthlyTotal: Decimal {
        schedules.reduce(Decimal.zero) { total, schedule in
            total + schedule.amount * schedule.recurrence.occurrencesPerMonth
        }
    }

    // MARK: - Schedule CRUD

    func createSchedule(_ schedule: ScheduledTransaction) {
        // Optimistic insert
        schedules.append(schedule)
        schedules.sort { $0.nextDate < $1.nextDate }

        Task {
            do {
                try await syncService.createSchedule(schedule)
                loadData()
            } catch {
                schedules.removeAll { $0.id == schedule.id }
                mutationError = error.localizedDescription
            }
        }
    }

    func updateSchedule(_ schedule: ScheduledTransaction) {
        guard let idx = schedules.firstIndex(where: { $0.id == schedule.id }) else { return }
        let original = schedules[idx]

        // Optimistic update
        schedules[idx] = schedule
        schedules.sort { $0.nextDate < $1.nextDate }

        Task {
            do {
                try await syncService.updateSchedule(schedule)
                loadData()
            } catch {
                if let revertIdx = schedules.firstIndex(where: { $0.id == schedule.id }) {
                    schedules[revertIdx] = original
                    schedules.sort { $0.nextDate < $1.nextDate }
                }
                mutationError = error.localizedDescription
            }
        }
    }

    func deleteSchedule(id: String) {
        guard let idx = schedules.firstIndex(where: { $0.id == id }) else { return }
        let original = schedules[idx]

        // Optimistic remove
        schedules.remove(at: idx)

        Task {
            do {
                try await syncService.deleteSchedule(id: id)
                loadData()
            } catch {
                schedules.append(original)
                schedules.sort { $0.nextDate < $1.nextDate }
                mutationError = error.localizedDescription
            }
        }
    }

    // MARK: - Transaction Matching

    /// Returns candidate transactions for matching against a schedule.
    /// Filters by ±30% amount tolerance, excludes already-matched, sorted by date proximity.
    func candidateTransactions(for schedule: ScheduledTransaction) -> [Transaction] {
        let scheduleAmount = abs(schedule.amount)
        let tolerance = scheduleAmount * Decimal(string: "0.3")!

        return transactions
            .filter { tx in
                !matchedTransactionIds.contains(tx.id)
                    && abs(abs(tx.amount) - scheduleAmount) <= tolerance
            }
            .sorted { tx1, tx2 in
                let d1 = abs(tx1.date.compare(schedule.nextDate).rawValue)
                let d2 = abs(tx2.date.compare(schedule.nextDate).rawValue)
                return d1 < d2
            }
    }

    func matchTransaction(scheduleId: String, transactionId: String) {
        guard let schedule = schedules.first(where: { $0.id == scheduleId }) else { return }

        // Optimistic: add to matched set
        matchedTransactionIds.insert(transactionId)

        Task {
            do {
                try await syncService.matchTransaction(
                    scheduleId: scheduleId,
                    transactionId: transactionId
                )

                // After matching, advance the schedule or delete if one-time
                if schedule.recurrence == .once {
                    try await syncService.deleteSchedule(id: scheduleId)
                } else if let nextDate = calculateNextDate(
                    after: schedule.nextDate, recurrence: schedule.recurrence
                ) {
                    let updated = ScheduledTransaction(
                        id: schedule.id, description: schedule.description,
                        category: schedule.category, amount: schedule.amount,
                        currency: schedule.currency, recurrence: schedule.recurrence,
                        nextDate: nextDate, createdAt: schedule.createdAt
                    )
                    try await syncService.updateSchedule(updated)
                }

                loadData()
            } catch {
                matchedTransactionIds.remove(transactionId)
                mutationError = error.localizedDescription
            }
        }
    }

    // MARK: - Suggestions

    func acceptSuggestion(_ suggestion: RecurringSuggestion) {
        let schedule = ScheduledTransaction(
            id: UUID().uuidString,
            description: suggestion.description,
            category: suggestion.category,
            amount: suggestion.meanAmount,
            currency: "DKK",
            recurrence: suggestion.recurrence,
            nextDate: suggestion.nextDate,
            createdAt: Formatters.dayParser.string(from: Date())
        )

        // Optimistic: remove from suggestions, add to schedules
        suggestions.removeAll { $0.id == suggestion.id }
        createSchedule(schedule)
    }

    func ignoreSuggestion(id: String) {
        guard let idx = suggestions.firstIndex(where: { $0.id == id }) else { return }
        let original = suggestions[idx]

        // Optimistic remove
        suggestions.remove(at: idx)

        Task {
            do {
                try await syncService.ignoreSuggestion(id: id)
            } catch {
                suggestions.append(original)
                mutationError = error.localizedDescription
            }
        }
    }
}

/// Calculates the next occurrence date for a recurrence pattern.
func calculateNextDate(after dateStr: String, recurrence: Recurrence) -> String? {
    guard let date = Formatters.dayParser.date(from: dateStr) else { return nil }
    let cal = Calendar.current

    let next: Date?
    switch recurrence {
    case .once:
        return nil
    case .weekly:
        next = cal.date(byAdding: .day, value: 7, to: date)
    case .biweekly:
        next = cal.date(byAdding: .day, value: 14, to: date)
    case .monthly(let day):
        guard var nextMonth = cal.date(byAdding: .month, value: 1, to: date) else { return nil }
        var comps = cal.dateComponents([.year, .month], from: nextMonth)
        comps.day = min(day, cal.range(of: .day, in: .month, for: nextMonth)?.count ?? day)
        next = cal.date(from: comps)
    case .monthlyLast:
        guard let nextMonth = cal.date(byAdding: .month, value: 1, to: date),
              let range = cal.range(of: .day, in: .month, for: nextMonth) else { return nil }
        var comps = cal.dateComponents([.year, .month], from: nextMonth)
        comps.day = range.count
        next = cal.date(from: comps)
    case .bimonthly:
        next = cal.date(byAdding: .month, value: 2, to: date)
    case .quarterly:
        next = cal.date(byAdding: .month, value: 3, to: date)
    case .semiannual:
        next = cal.date(byAdding: .month, value: 6, to: date)
    case .yearly:
        next = cal.date(byAdding: .year, value: 1, to: date)
    }

    guard let nextDate = next else { return nil }
    return Formatters.dayParser.string(from: nextDate)
}
