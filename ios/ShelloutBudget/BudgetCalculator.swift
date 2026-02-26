import Foundation

/// Ports the budget calculation logic from the Rust codebase.
enum BudgetCalculator {

    // MARK: - Public API

    /// Calculate category sums for a given month.
    ///
    /// This is the main entry point, mirroring `create_category_sums` from `calculations.rs`.
    static func calculateCategorySums(
        transactions: [Transaction],
        allBudgets: [String: [String: Decimal]],
        schedules: [ScheduledTransaction],
        targets: [CategoryTarget],
        inflowCategories: Set<String>,
        budgetStartDate: String?,
        month: String
    ) -> [CategorySum] {
        let todayMonth = currentMonth()
        let budgets = allBudgets[month] ?? [:]

        // Calculate rollover from all prior months
        let rolloverResult = calculateRolloverForMonth(
            transactions: transactions,
            allBudgets: allBudgets,
            budgetStartDate: budgetStartDate,
            inflowCategories: inflowCategories,
            schedules: schedules,
            targetMonth: month
        )

        // Calculate this month's per-category totals
        let monthTotals = calculateMonthlyTotals(
            transactions: transactions,
            month: month,
            budgetStartDate: budgetStartDate
        )

        // Build category sums
        var sums: [CategorySum] = []
        // Collect all categories from totals and budgets
        var allCategories = Set(monthTotals.keys)
        for cat in budgets.keys { allCategories.insert(cat) }
        for (cat, rollover) in rolloverResult.rollovers where rollover != 0 {
            allCategories.insert(cat)
        }

        for category in allCategories {
            let totals = monthTotals[category]
            let inf = totals?.inflow ?? 0
            let out = totals?.outflow ?? 0
            let budget = budgets[category]
            let rollover = rolloverResult.rollovers[category] ?? 0
            let scheduledDue = calculateScheduledDue(
                schedules: schedules, category: category, month: month
            )
            let net = inf - out
            let accumulatedSavings = max(rollover + net, 0)
            let savingsResult = calculateScheduledSavingsNeeded(
                schedules: schedules,
                category: category,
                viewingMonth: month,
                accumulatedSavings: accumulatedSavings,
                todayMonth: todayMonth
            )
            let targetNeeded = calculateTargetNeeded(
                targets: targets, category: category, currentMonth: month
            )
            let hasTransactions = totals?.hasTransactions ?? false
            let allCleared = !hasTransactions || (totals?.allCleared ?? true)

            sums.append(CategorySum(
                category: category,
                rollover: rollover,
                inflow: inf,
                outflow: out,
                budget: budget,
                scheduledDue: scheduledDue,
                scheduledSavingsNeeded: savingsResult.needed,
                scheduledSavingsAccumulated: savingsResult.accumulated,
                targetNeeded: targetNeeded,
                allCleared: allCleared
            ))
        }
        return sums
    }

    /// Returns the current month as "YYYY-MM".
    static func currentMonth() -> String {
        let now = Date()
        let cal = Calendar.current
        let y = cal.component(.year, from: now)
        let m = cal.component(.month, from: now)
        return String(format: "%d-%02d", y, m)
    }

    // MARK: - Monthly Totals (from calculations.rs:358-397)

    struct CategoryTotals {
        var inflow: Decimal = 0
        var outflow: Decimal = 0
        var allCleared: Bool = true
        var hasTransactions: Bool = false
    }

    /// Group transactions by category for a given month, summing inflow/outflow.
    static func calculateMonthlyTotals(
        transactions: [Transaction],
        month: String,
        budgetStartDate: String?
    ) -> [String: CategoryTotals] {
        var result: [String: CategoryTotals] = [:]

        // Seed with all known categories
        for t in transactions where t.isOnOrAfter(budgetStartDate: budgetStartDate) {
            let cat = t.displayCategory
            if result[cat] == nil { result[cat] = CategoryTotals() }
        }

        for t in transactions {
            guard t.effectiveMonth == month,
                  t.isOnOrAfter(budgetStartDate: budgetStartDate)
            else { continue }

            let cat = t.displayCategory
            var totals = result[cat] ?? CategoryTotals()
            if t.amount >= 0 {
                totals.inflow += t.amount
            } else {
                totals.outflow += abs(t.amount)
            }
            totals.hasTransactions = true
            if !t.cleared { totals.allCleared = false }
            result[cat] = totals
        }
        return result
    }

    // MARK: - Rollover (from rollover.rs:17-116)

    struct RolloverResult {
        var rollovers: [String: Decimal] = [:]
        var totalOverspent: Decimal = 0
        var overbudgetRollover: Decimal = 0
    }

    /// Iterate all months before target month, accumulate per-category rollover.
    static func calculateRolloverForMonth(
        transactions: [Transaction],
        allBudgets: [String: [String: Decimal]],
        budgetStartDate: String?,
        inflowCategories: Set<String>,
        schedules: [ScheduledTransaction],
        targetMonth: String
    ) -> RolloverResult {
        // Collect all categories
        var allCategories = Set<String>()
        for t in transactions where t.isOnOrAfter(budgetStartDate: budgetStartDate) {
            allCategories.insert(t.displayCategory)
        }
        for monthBudgets in allBudgets.values {
            for cat in monthBudgets.keys { allCategories.insert(cat) }
        }
        for s in schedules { allCategories.insert(s.category) }

        // Collect all months before target
        var allMonths = Set<String>()
        for t in transactions where t.isOnOrAfter(budgetStartDate: budgetStartDate) {
            allMonths.insert(extractMonth(t.date))
        }
        for m in allBudgets.keys { allMonths.insert(m) }
        for s in schedules {
            if s.nextDate.count >= 7 {
                allMonths.insert(String(s.nextDate.prefix(7)))
            }
        }
        let monthsToProcess = allMonths.sorted().filter { $0 < targetMonth }

        // Initialize rollovers
        var rollovers: [String: Decimal] = [:]
        for cat in allCategories { rollovers[cat] = 0 }
        var totalOverspent: Decimal = 0
        var overbudgetRollover: Decimal = 0

        for month in monthsToProcess {
            let monthTotals = calculateMonthlyTotals(
                transactions: transactions, month: month, budgetStartDate: budgetStartDate
            )
            let scheduledDues = calculateScheduledDuesForMonth(schedules: schedules, month: month)

            // Calculate inflow for this month
            let monthInflow: Decimal = monthTotals
                .filter { inflowCategories.contains($0.key) }
                .reduce(0) { $0 + $1.value.inflow }

            // Calculate total budget for this month (non-inflow only)
            let monthBudget: Decimal = (allBudgets[month] ?? [:])
                .filter { !inflowCategories.contains($0.key) }
                .reduce(0) { $0 + $1.value }

            // Update cumulative overbudget
            overbudgetRollover = max(overbudgetRollover + monthBudget - monthInflow, 0)

            // Process rollovers for each category
            for category in allCategories {
                let currentRollover = rollovers[category] ?? 0
                let budget = allBudgets[month]?[category] ?? 0
                let totals = monthTotals[category]
                let inf = totals?.inflow ?? 0
                let out = totals?.outflow ?? 0
                let net = inf - out
                let scheduledDue = scheduledDues[category] ?? 0
                let balance = net + budget - scheduledDue
                let newRollover = currentRollover + balance
                if newRollover < 0 {
                    totalOverspent += abs(newRollover)
                    rollovers[category] = 0
                } else {
                    rollovers[category] = newRollover
                }
            }

            // Reset inflow categories
            for cat in inflowCategories {
                rollovers[cat] = 0
            }
        }

        return RolloverResult(
            rollovers: rollovers,
            totalOverspent: totalOverspent,
            overbudgetRollover: overbudgetRollover
        )
    }

    // MARK: - Scheduled Due (from calculations.rs:197-208)

    /// Sum of |amount| for schedules due this month with negative amounts.
    static func calculateScheduledDue(
        schedules: [ScheduledTransaction],
        category: String,
        month: String
    ) -> Decimal {
        schedules
            .filter { $0.category == category && $0.nextDate.hasPrefix(month) && $0.amount < 0 }
            .reduce(0) { $0 + abs($1.amount) }
    }

    /// Helper for rollover: scheduled dues by category for a month.
    private static func calculateScheduledDuesForMonth(
        schedules: [ScheduledTransaction],
        month: String
    ) -> [String: Decimal] {
        var dues: [String: Decimal] = [:]
        for s in schedules where s.amount < 0 {
            let scheduleMonth = String(s.nextDate.prefix(7))
            if scheduleMonth == month {
                dues[s.category, default: 0] += abs(s.amount)
            }
        }
        return dues
    }

    // MARK: - Scheduled Savings (from calculations.rs:210-290)

    struct ScheduledSavingsResult {
        let needed: Decimal
        let accumulated: Decimal
    }

    /// Spread future scheduled payment obligations across remaining months.
    static func calculateScheduledSavingsNeeded(
        schedules: [ScheduledTransaction],
        category: String,
        viewingMonth: String,
        accumulatedSavings: Decimal,
        todayMonth: String
    ) -> ScheduledSavingsResult {
        // Historical months don't need savings calculations
        if viewingMonth < todayMonth {
            return ScheduledSavingsResult(needed: 0, accumulated: 0)
        }

        var totalNeeded: Decimal = 0
        var totalObligation: Decimal = 0

        for schedule in schedules {
            guard schedule.category == category, schedule.amount < 0 else { continue }
            let amountNeeded = abs(schedule.amount)
            let scheduleMonth = String(schedule.nextDate.prefix(7))

            // Skip if due this month
            if viewingMonth == scheduleMonth { continue }

            // Once recurrence
            if schedule.recurrence == .once {
                if viewingMonth >= scheduleMonth { continue }
                let monthsUntilDue = monthsBetween(from: viewingMonth, to: scheduleMonth)
                if monthsUntilDue < 1 { continue }
                totalObligation += amountNeeded
                let remaining = max(amountNeeded - accumulatedSavings, 0)
                let monthsToSpread = monthsUntilDue + 1
                totalNeeded += roundTo2(remaining / Decimal(monthsToSpread))
                continue
            }

            // Past due date - use steady state for recurring
            if viewingMonth > scheduleMonth {
                totalNeeded += roundTo2(amountNeeded * schedule.recurrence.occurrencesPerMonth)
                continue
            }

            // Monthly or faster recurrence - no savings needed between payments
            if schedule.recurrence.occurrencesPerMonth >= 1 { continue }

            // Future month before due date
            let monthsUntilDue = monthsBetween(from: viewingMonth, to: scheduleMonth)
            if monthsUntilDue < 1 { continue }
            totalObligation += amountNeeded
            let remaining = max(amountNeeded - accumulatedSavings, 0)
            totalNeeded += roundTo2(remaining / Decimal(monthsUntilDue))
        }

        let accumulatedReserved = max(min(accumulatedSavings, totalObligation), 0)
        return ScheduledSavingsResult(
            needed: roundTo2(totalNeeded),
            accumulated: roundTo2(accumulatedReserved)
        )
    }

    // MARK: - Target Needed (from calculations.rs:303-339)

    /// Monthly savings toward targets.
    static func calculateTargetNeeded(
        targets: [CategoryTarget],
        category: String,
        currentMonth: String
    ) -> Decimal {
        guard let target = targets.first(where: { $0.categoryName == category }) else {
            return 0
        }

        // Handle recurring targets
        if let recurrence = target.recurrence {
            let targetMonth = String(target.targetDate.prefix(7))
            if !targetMonth.isEmpty && monthsBetween(from: currentMonth, to: targetMonth) < 0 {
                return 0
            }
            return roundTo2(target.targetAmount * recurrence.occurrencesPerMonth)
        }

        // One-time target
        let remainingToSave = target.targetAmount - target.savedAmount
        if remainingToSave <= 0 { return 0 }

        let targetMonth = String(target.targetDate.prefix(7))
        let monthsRemaining = monthsBetween(from: currentMonth, to: targetMonth)
        if monthsRemaining <= 0 {
            return remainingToSave
        }
        return roundTo2(remainingToSave / Decimal(monthsRemaining))
    }

    // MARK: - Helpers

    static func extractMonth(_ date: String) -> String {
        String(date.prefix(7))
    }

    static func monthsBetween(from: String, to: String) -> Int {
        guard let (fromYear, fromMonth) = parseMonth(from),
              let (toYear, toMonth) = parseMonth(to)
        else { return 0 }
        return (toYear - fromYear) * 12 + (toMonth - fromMonth)
    }

    static func parseMonth(_ m: String) -> (Int, Int)? {
        let parts = m.split(separator: "-")
        guard parts.count >= 2,
              let year = Int(parts[0]),
              let month = Int(parts[1])
        else { return nil }
        return (year, month)
    }

    private static func roundTo2(_ value: Decimal) -> Decimal {
        var result = value
        var rounded = Decimal()
        NSDecimalRound(&rounded, &result, 2, .plain)
        return rounded
    }
}
