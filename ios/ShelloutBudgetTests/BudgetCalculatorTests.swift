import XCTest
@testable import ShelloutBudget

final class BudgetCalculatorHelperTests: XCTestCase {

    // MARK: - extractMonth

    func testExtractMonth() {
        XCTAssertEqual(BudgetCalculator.extractMonth("2025-06-15"), "2025-06")
        XCTAssertEqual(BudgetCalculator.extractMonth("2025-12-01"), "2025-12")
    }

    // MARK: - parseMonth

    func testParseMonthValid() {
        let result = BudgetCalculator.parseMonth("2025-06")
        XCTAssertEqual(result?.0, 2025)
        XCTAssertEqual(result?.1, 6)
    }

    func testParseMonthWithDay() {
        // Should still parse the year and month even with extra parts
        let result = BudgetCalculator.parseMonth("2025-06-15")
        XCTAssertEqual(result?.0, 2025)
        XCTAssertEqual(result?.1, 6)
    }

    func testParseMonthInvalid() {
        XCTAssertNil(BudgetCalculator.parseMonth("invalid"))
        XCTAssertNil(BudgetCalculator.parseMonth("2025"))
        XCTAssertNil(BudgetCalculator.parseMonth(""))
    }

    // MARK: - monthsBetween

    func testMonthsBetweenSameMonth() {
        XCTAssertEqual(BudgetCalculator.monthsBetween(from: "2025-06", to: "2025-06"), 0)
    }

    func testMonthsBetweenForward() {
        XCTAssertEqual(BudgetCalculator.monthsBetween(from: "2025-01", to: "2025-06"), 5)
    }

    func testMonthsBetweenCrossYear() {
        XCTAssertEqual(BudgetCalculator.monthsBetween(from: "2025-10", to: "2026-02"), 4)
    }

    func testMonthsBetweenBackward() {
        XCTAssertEqual(BudgetCalculator.monthsBetween(from: "2025-06", to: "2025-01"), -5)
    }

    func testMonthsBetweenFullYear() {
        XCTAssertEqual(BudgetCalculator.monthsBetween(from: "2025-01", to: "2026-01"), 12)
    }
}

// MARK: - Monthly Totals

final class MonthlyTotalsTests: XCTestCase {

    private func makeTx(
        date: String,
        category: String = "Food",
        userCategory: String? = nil,
        amount: Decimal,
        cleared: Bool = false,
        nextMonth: Bool = false,
        account: String = "Checking"
    ) -> Transaction {
        Transaction(
            id: UUID().uuidString, accountName: account, date: date,
            description: "Test", categoryName: category,
            userCategory: userCategory, amount: amount,
            balance: 0, currency: "DKK",
            cleared: cleared, nextMonth: nextMonth
        )
    }

    func testGroupsByCategory() {
        let txs = [
            makeTx(date: "2025-06-01", category: "Food", amount: -50),
            makeTx(date: "2025-06-15", category: "Food", amount: -30),
            makeTx(date: "2025-06-10", category: "Transport", amount: -20),
        ]
        let totals = BudgetCalculator.calculateMonthlyTotals(
            transactions: txs, month: "2025-06", budgetStartDate: nil
        )
        XCTAssertEqual(totals["Food"]?.outflow, 80)
        XCTAssertEqual(totals["Transport"]?.outflow, 20)
    }

    func testSeparatesInflowAndOutflow() {
        let txs = [
            makeTx(date: "2025-06-01", category: "Salary", amount: 5000),
            makeTx(date: "2025-06-15", category: "Food", amount: -200),
        ]
        let totals = BudgetCalculator.calculateMonthlyTotals(
            transactions: txs, month: "2025-06", budgetStartDate: nil
        )
        XCTAssertEqual(totals["Salary"]?.inflow, 5000)
        XCTAssertEqual(totals["Salary"]?.outflow, 0)
        XCTAssertEqual(totals["Food"]?.outflow, 200)
        XCTAssertEqual(totals["Food"]?.inflow, 0)
    }

    func testFiltersToCorrectMonth() {
        let txs = [
            makeTx(date: "2025-05-15", category: "Food", amount: -100),
            makeTx(date: "2025-06-15", category: "Food", amount: -50),
            makeTx(date: "2025-07-15", category: "Food", amount: -75),
        ]
        let totals = BudgetCalculator.calculateMonthlyTotals(
            transactions: txs, month: "2025-06", budgetStartDate: nil
        )
        XCTAssertEqual(totals["Food"]?.outflow, 50)
        XCTAssertTrue(totals["Food"]?.hasTransactions ?? false)
    }

    func testNextMonthTransactionsShiftMonth() {
        let txs = [
            makeTx(date: "2025-06-28", category: "Rent", amount: -1000, nextMonth: true),
        ]
        // This transaction should appear in July, not June
        let juneTotals = BudgetCalculator.calculateMonthlyTotals(
            transactions: txs, month: "2025-06", budgetStartDate: nil
        )
        let julyTotals = BudgetCalculator.calculateMonthlyTotals(
            transactions: txs, month: "2025-07", budgetStartDate: nil
        )
        XCTAssertEqual(juneTotals["Rent"]?.outflow ?? 0, 0)
        XCTAssertEqual(julyTotals["Rent"]?.outflow, 1000)
    }

    func testBudgetStartDateFiltersOldTransactions() {
        let txs = [
            makeTx(date: "2024-12-15", category: "Food", amount: -100),
            makeTx(date: "2025-06-15", category: "Food", amount: -50),
        ]
        let totals = BudgetCalculator.calculateMonthlyTotals(
            transactions: txs, month: "2025-06", budgetStartDate: "2025-01-01"
        )
        // Only June transaction should be counted
        XCTAssertEqual(totals["Food"]?.outflow, 50)
    }

    func testClearedTracking() {
        let txs = [
            makeTx(date: "2025-06-01", category: "Food", amount: -50, cleared: true),
            makeTx(date: "2025-06-15", category: "Food", amount: -30, cleared: true),
        ]
        let totals = BudgetCalculator.calculateMonthlyTotals(
            transactions: txs, month: "2025-06", budgetStartDate: nil
        )
        XCTAssertTrue(totals["Food"]?.allCleared ?? false)
    }

    func testNotAllCleared() {
        let txs = [
            makeTx(date: "2025-06-01", category: "Food", amount: -50, cleared: true),
            makeTx(date: "2025-06-15", category: "Food", amount: -30, cleared: false),
        ]
        let totals = BudgetCalculator.calculateMonthlyTotals(
            transactions: txs, month: "2025-06", budgetStartDate: nil
        )
        XCTAssertFalse(totals["Food"]?.allCleared ?? true)
    }

    func testUsesUserCategoryWhenSet() {
        let txs = [
            makeTx(date: "2025-06-01", category: "Uncategorized", userCategory: "Groceries", amount: -50),
        ]
        let totals = BudgetCalculator.calculateMonthlyTotals(
            transactions: txs, month: "2025-06", budgetStartDate: nil
        )
        XCTAssertEqual(totals["Groceries"]?.outflow, 50)
        // "Uncategorized" should not appear — displayCategory resolves to "Groceries"
        XCTAssertNil(totals["Uncategorized"])
    }
}

// MARK: - Scheduled Due

final class ScheduledDueTests: XCTestCase {

    private func makeSchedule(
        category: String = "Bills",
        amount: Decimal = -100,
        nextDate: String = "2025-06-01",
        recurrence: Recurrence = .monthly(day: 1)
    ) -> ScheduledTransaction {
        ScheduledTransaction(
            id: UUID().uuidString, description: "Test",
            category: category, amount: amount,
            currency: "DKK", recurrence: recurrence,
            nextDate: nextDate, createdAt: "2025-01-01"
        )
    }

    func testScheduleDueThisMonth() {
        let schedules = [makeSchedule(amount: -100, nextDate: "2025-06-01")]
        let due = BudgetCalculator.calculateScheduledDue(
            schedules: schedules, category: "Bills", month: "2025-06"
        )
        XCTAssertEqual(due, 100)
    }

    func testScheduleDueDifferentMonth() {
        let schedules = [makeSchedule(amount: -100, nextDate: "2025-07-01")]
        let due = BudgetCalculator.calculateScheduledDue(
            schedules: schedules, category: "Bills", month: "2025-06"
        )
        XCTAssertEqual(due, 0)
    }

    func testScheduleDueDifferentCategory() {
        let schedules = [makeSchedule(category: "Insurance", amount: -200, nextDate: "2025-06-15")]
        let due = BudgetCalculator.calculateScheduledDue(
            schedules: schedules, category: "Bills", month: "2025-06"
        )
        XCTAssertEqual(due, 0)
    }

    func testScheduleDueIgnoresPositiveAmounts() {
        let schedules = [makeSchedule(amount: 100, nextDate: "2025-06-01")]
        let due = BudgetCalculator.calculateScheduledDue(
            schedules: schedules, category: "Bills", month: "2025-06"
        )
        XCTAssertEqual(due, 0)
    }

    func testScheduleDueMultipleInSameMonth() {
        let schedules = [
            makeSchedule(amount: -100, nextDate: "2025-06-01"),
            makeSchedule(amount: -50, nextDate: "2025-06-15"),
        ]
        let due = BudgetCalculator.calculateScheduledDue(
            schedules: schedules, category: "Bills", month: "2025-06"
        )
        XCTAssertEqual(due, 150)
    }
}

// MARK: - Target Needed

final class TargetNeededTests: XCTestCase {

    func testNoTarget() {
        let needed = BudgetCalculator.calculateTargetNeeded(
            targets: [], category: "Vacation", currentMonth: "2025-06"
        )
        XCTAssertEqual(needed, 0)
    }

    func testOneTimeTargetSpreadsOverMonths() {
        let target = CategoryTarget(
            id: "t1", categoryName: "Vacation",
            targetAmount: 1200, targetDate: "2026-06",
            savedAmount: 0, createdAt: "2025-01-01",
            recurrence: nil
        )
        // 12 months from 2025-06 to 2026-06
        let needed = BudgetCalculator.calculateTargetNeeded(
            targets: [target], category: "Vacation", currentMonth: "2025-06"
        )
        XCTAssertEqual(needed, 100) // 1200 / 12
    }

    func testOneTimeTargetAccountsForSaved() {
        let target = CategoryTarget(
            id: "t1", categoryName: "Vacation",
            targetAmount: 1200, targetDate: "2026-06",
            savedAmount: 600, createdAt: "2025-01-01",
            recurrence: nil
        )
        let needed = BudgetCalculator.calculateTargetNeeded(
            targets: [target], category: "Vacation", currentMonth: "2025-06"
        )
        XCTAssertEqual(needed, 50) // (1200 - 600) / 12
    }

    func testOneTimeTargetFullySaved() {
        let target = CategoryTarget(
            id: "t1", categoryName: "Vacation",
            targetAmount: 1200, targetDate: "2026-06",
            savedAmount: 1200, createdAt: "2025-01-01",
            recurrence: nil
        )
        let needed = BudgetCalculator.calculateTargetNeeded(
            targets: [target], category: "Vacation", currentMonth: "2025-06"
        )
        XCTAssertEqual(needed, 0)
    }

    func testOneTimeTargetPastDue() {
        let target = CategoryTarget(
            id: "t1", categoryName: "Vacation",
            targetAmount: 1200, targetDate: "2025-03",
            savedAmount: 600, createdAt: "2025-01-01",
            recurrence: nil
        )
        // Past due: return full remaining amount
        let needed = BudgetCalculator.calculateTargetNeeded(
            targets: [target], category: "Vacation", currentMonth: "2025-06"
        )
        XCTAssertEqual(needed, 600)
    }

    func testRecurringMonthlyTarget() {
        let target = CategoryTarget(
            id: "t1", categoryName: "Rent",
            targetAmount: 1500, targetDate: "",
            savedAmount: 0, createdAt: "2025-01-01",
            recurrence: .monthly(day: 1)
        )
        let needed = BudgetCalculator.calculateTargetNeeded(
            targets: [target], category: "Rent", currentMonth: "2025-06"
        )
        XCTAssertEqual(needed, 1500) // 1500 * 1 occurrence/month
    }

    func testRecurringYearlyTarget() {
        let target = CategoryTarget(
            id: "t1", categoryName: "Insurance",
            targetAmount: 1200, targetDate: "",
            savedAmount: 0, createdAt: "2025-01-01",
            recurrence: .yearly
        )
        let needed = BudgetCalculator.calculateTargetNeeded(
            targets: [target], category: "Insurance", currentMonth: "2025-06"
        )
        XCTAssertEqual(needed, 100) // 1200 / 12
    }

    func testRecurringTargetPastEndDate() {
        let target = CategoryTarget(
            id: "t1", categoryName: "Subscription",
            targetAmount: 120, targetDate: "2025-03",
            savedAmount: 0, createdAt: "2025-01-01",
            recurrence: .monthly(day: 1)
        )
        // Past end date: return 0
        let needed = BudgetCalculator.calculateTargetNeeded(
            targets: [target], category: "Subscription", currentMonth: "2025-06"
        )
        XCTAssertEqual(needed, 0)
    }
}

// MARK: - Rollover

final class RolloverTests: XCTestCase {

    func testBudgetAccumulatesAcrossMonths() {
        let allBudgets: [String: [String: Decimal]] = [
            "2026-02": ["TestCat": 100],
            "2026-03": ["TestCat": 100],
        ]

        let febResult = BudgetCalculator.calculateRolloverForMonth(
            transactions: [], allBudgets: allBudgets,
            budgetStartDate: nil, inflowCategories: [],
            schedules: [], targetMonth: "2026-02"
        )
        XCTAssertEqual(febResult.rollovers["TestCat"], 0, "Feb rollover should be 0 at start")

        let marResult = BudgetCalculator.calculateRolloverForMonth(
            transactions: [], allBudgets: allBudgets,
            budgetStartDate: nil, inflowCategories: [],
            schedules: [], targetMonth: "2026-03"
        )
        XCTAssertEqual(marResult.rollovers["TestCat"], 100, "Mar rollover should be 100")

        let aprResult = BudgetCalculator.calculateRolloverForMonth(
            transactions: [], allBudgets: allBudgets,
            budgetStartDate: nil, inflowCategories: [],
            schedules: [], targetMonth: "2026-04"
        )
        XCTAssertEqual(aprResult.rollovers["TestCat"], 200, "Apr rollover should be 200")
    }

    func testInflowCategoriesResetRollover() {
        let allBudgets: [String: [String: Decimal]] = [
            "2026-02": ["IncomeCat": 100],
            "2026-03": ["IncomeCat": 100],
        ]
        let inflowCategories: Set<String> = ["IncomeCat"]

        let marResult = BudgetCalculator.calculateRolloverForMonth(
            transactions: [], allBudgets: allBudgets,
            budgetStartDate: nil, inflowCategories: inflowCategories,
            schedules: [], targetMonth: "2026-03"
        )
        XCTAssertEqual(marResult.rollovers["IncomeCat"], 0)

        let aprResult = BudgetCalculator.calculateRolloverForMonth(
            transactions: [], allBudgets: allBudgets,
            budgetStartDate: nil, inflowCategories: inflowCategories,
            schedules: [], targetMonth: "2026-04"
        )
        XCTAssertEqual(aprResult.rollovers["IncomeCat"], 0)
    }

    func testScheduledDueConsumesRollover() {
        let schedule = ScheduledTransaction(
            id: "s1", description: "Payment", category: "TestCat",
            amount: -100, currency: "DKK",
            recurrence: .monthly(day: 1), nextDate: "2026-03-01",
            createdAt: "2026-01-01"
        )
        let allBudgets: [String: [String: Decimal]] = [
            "2026-02": ["TestCat": 100],
            "2026-03": ["TestCat": 100],
        ]

        let marResult = BudgetCalculator.calculateRolloverForMonth(
            transactions: [], allBudgets: allBudgets,
            budgetStartDate: nil, inflowCategories: [],
            schedules: [schedule], targetMonth: "2026-03"
        )
        XCTAssertEqual(marResult.rollovers["TestCat"], 100, "Mar: budgeted 100 in Feb")

        let aprResult = BudgetCalculator.calculateRolloverForMonth(
            transactions: [], allBudgets: allBudgets,
            budgetStartDate: nil, inflowCategories: [],
            schedules: [schedule], targetMonth: "2026-04"
        )
        // Feb budget 100 + Mar budget 100 - Mar scheduled due 100 = 100
        XCTAssertEqual(aprResult.rollovers["TestCat"], 100)
    }

    func testOverspendingClampsToZero() {
        let txs = [
            Transaction(
                id: "t1", accountName: "Checking", date: "2026-02-15",
                description: "Splurge", categoryName: "Food",
                userCategory: nil, amount: -500,
                balance: 0, currency: "DKK",
                cleared: false, nextMonth: false
            ),
        ]
        let allBudgets: [String: [String: Decimal]] = [
            "2026-02": ["Food": 100],
        ]

        let marResult = BudgetCalculator.calculateRolloverForMonth(
            transactions: txs, allBudgets: allBudgets,
            budgetStartDate: nil, inflowCategories: [],
            schedules: [], targetMonth: "2026-03"
        )
        // Budget 100, outflow 500 -> balance = -400, clamped to 0
        XCTAssertEqual(marResult.rollovers["Food"], 0)
        XCTAssertEqual(marResult.totalOverspent, 400)
    }

    func testOverbudgetRollover() {
        // Budget exceeds inflow -> overbudget accumulates
        let txs = [
            Transaction(
                id: "t1", accountName: "Checking", date: "2026-02-01",
                description: "Salary", categoryName: "Income",
                userCategory: nil, amount: 3000,
                balance: 0, currency: "DKK",
                cleared: true, nextMonth: false
            ),
        ]
        let allBudgets: [String: [String: Decimal]] = [
            "2026-02": ["Food": 2000, "Rent": 2000],
        ]
        let inflowCategories: Set<String> = ["Income"]

        let marResult = BudgetCalculator.calculateRolloverForMonth(
            transactions: txs, allBudgets: allBudgets,
            budgetStartDate: nil, inflowCategories: inflowCategories,
            schedules: [], targetMonth: "2026-03"
        )
        // Inflow = 3000, budgeted = 4000, overbudget = 1000
        XCTAssertEqual(marResult.overbudgetRollover, 1000)
    }

    func testBudgetStartDateFiltersRolloverTransactions() {
        let txs = [
            Transaction(
                id: "t1", accountName: "Checking", date: "2024-06-15",
                description: "Old", categoryName: "Food",
                userCategory: nil, amount: -1000,
                balance: 0, currency: "DKK",
                cleared: true, nextMonth: false
            ),
            Transaction(
                id: "t2", accountName: "Checking", date: "2025-02-15",
                description: "New", categoryName: "Food",
                userCategory: nil, amount: -50,
                balance: 0, currency: "DKK",
                cleared: true, nextMonth: false
            ),
        ]
        let allBudgets: [String: [String: Decimal]] = [
            "2025-02": ["Food": 200],
        ]

        let result = BudgetCalculator.calculateRolloverForMonth(
            transactions: txs, allBudgets: allBudgets,
            budgetStartDate: "2025-01-01", inflowCategories: [],
            schedules: [], targetMonth: "2025-03"
        )
        // Only Feb transaction counted: budget 200 - outflow 50 = 150 rollover
        // Old transaction excluded by budgetStartDate
        XCTAssertEqual(result.rollovers["Food"], 150)
    }
}

// MARK: - Scheduled Savings Needed

final class ScheduledSavingsTests: XCTestCase {

    private func makeSchedule(
        category: String = "Bills",
        amount: Decimal = -100,
        nextDate: String = "2025-09-01",
        recurrence: Recurrence = .once
    ) -> ScheduledTransaction {
        ScheduledTransaction(
            id: UUID().uuidString, description: "Test",
            category: category, amount: amount,
            currency: "DKK", recurrence: recurrence,
            nextDate: nextDate, createdAt: "2025-01-01"
        )
    }

    func testHistoricalMonthReturnsZero() {
        let schedule = makeSchedule(nextDate: "2025-09-01")
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 0,
            todayMonth: "2025-08"
        )
        XCTAssertEqual(result.needed, 0)
        XCTAssertEqual(result.accumulated, 0)
    }

    func testOnceRecurrenceSpreadsOverMonths() {
        // Due in Sep, viewing Jun, 3 months away
        let schedule = makeSchedule(amount: -300, nextDate: "2025-09-01", recurrence: .once)
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 0,
            todayMonth: "2025-06"
        )
        // monthsBetween(Jun, Sep) = 3, monthsToSpread = 3+1 = 4
        XCTAssertEqual(result.needed, 75) // 300 / 4
        XCTAssertEqual(result.accumulated, 0)
    }

    func testOnceRecurrenceAccountsForSavings() {
        let schedule = makeSchedule(amount: -300, nextDate: "2025-09-01", recurrence: .once)
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 100,
            todayMonth: "2025-06"
        )
        // remaining = max(300 - 100, 0) = 200, monthsToSpread = 4
        XCTAssertEqual(result.needed, 50) // 200 / 4
        XCTAssertEqual(result.accumulated, 100)
    }

    func testOnceRecurrencePastDueSkipped() {
        // viewingMonth >= scheduleMonth and recurrence is once -> skip
        let schedule = makeSchedule(amount: -300, nextDate: "2025-06-01", recurrence: .once)
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-09", accumulatedSavings: 0,
            todayMonth: "2025-09"
        )
        XCTAssertEqual(result.needed, 0)
    }

    func testOnceRecurrenceDueThisMonthSkipped() {
        // Due this month -> handled by scheduledDue, not savings
        let schedule = makeSchedule(amount: -300, nextDate: "2025-06-01", recurrence: .once)
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 0,
            todayMonth: "2025-06"
        )
        XCTAssertEqual(result.needed, 0)
    }

    func testRecurringPastDueSteadyState() {
        // Quarterly schedule, past due -> use steady state rate
        let schedule = makeSchedule(
            amount: -300, nextDate: "2025-03-01", recurrence: .quarterly
        )
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 0,
            todayMonth: "2025-06"
        )
        // 300 * (1/3) = 100
        XCTAssertEqual(result.needed, 100)
    }

    func testRecurringMonthlySkipsSavings() {
        // Monthly recurrence has occurrencesPerMonth >= 1, so no savings needed
        let schedule = makeSchedule(
            amount: -100, nextDate: "2025-09-01", recurrence: .monthly(day: 1)
        )
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 0,
            todayMonth: "2025-06"
        )
        XCTAssertEqual(result.needed, 0)
    }

    func testRecurringWeeklySkipsSavings() {
        // Weekly recurrence has occurrencesPerMonth > 1
        let schedule = makeSchedule(
            amount: -50, nextDate: "2025-09-01", recurrence: .weekly
        )
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 0,
            todayMonth: "2025-06"
        )
        XCTAssertEqual(result.needed, 0)
    }

    func testRecurringQuarterlySpreadsUntilDue() {
        // Quarterly due in Sep, viewing Jun -> 3 months away
        let schedule = makeSchedule(
            amount: -300, nextDate: "2025-09-01", recurrence: .quarterly
        )
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 0,
            todayMonth: "2025-06"
        )
        // monthsBetween(Jun, Sep) = 3, remaining = 300, needed = 300/3 = 100
        XCTAssertEqual(result.needed, 100)
        XCTAssertEqual(result.accumulated, 0)
    }

    func testRecurringQuarterlyWithAccumulatedSavings() {
        let schedule = makeSchedule(
            amount: -300, nextDate: "2025-09-01", recurrence: .quarterly
        )
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 150,
            todayMonth: "2025-06"
        )
        // remaining = max(300-150, 0) = 150, 150/3 = 50
        XCTAssertEqual(result.needed, 50)
        // accumulated capped to totalObligation (300), so min(150, 300) = 150
        XCTAssertEqual(result.accumulated, 150)
    }

    func testAccumulatedSavingsCappedToObligation() {
        // More savings than the total obligation
        let schedule = makeSchedule(
            amount: -100, nextDate: "2025-09-01", recurrence: .quarterly
        )
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 500,
            todayMonth: "2025-06"
        )
        // remaining = max(100-500, 0) = 0, needed = 0
        XCTAssertEqual(result.needed, 0)
        // accumulated capped to totalObligation = 100
        XCTAssertEqual(result.accumulated, 100)
    }

    func testIgnoresPositiveAmounts() {
        let schedule = makeSchedule(amount: 100, nextDate: "2025-09-01", recurrence: .once)
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 0,
            todayMonth: "2025-06"
        )
        XCTAssertEqual(result.needed, 0)
    }

    func testIgnoresDifferentCategory() {
        let schedule = makeSchedule(
            category: "Insurance", amount: -300,
            nextDate: "2025-09-01", recurrence: .once
        )
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: [schedule], category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 0,
            todayMonth: "2025-06"
        )
        XCTAssertEqual(result.needed, 0)
    }

    func testMultipleSchedulesCombined() {
        let schedules = [
            makeSchedule(amount: -300, nextDate: "2025-09-01", recurrence: .quarterly),
            makeSchedule(amount: -600, nextDate: "2025-12-01", recurrence: .once),
        ]
        let result = BudgetCalculator.calculateScheduledSavingsNeeded(
            schedules: schedules, category: "Bills",
            viewingMonth: "2025-06", accumulatedSavings: 0,
            todayMonth: "2025-06"
        )
        // Quarterly: 300/3 = 100
        // Once: monthsBetween(Jun, Dec) = 6, monthsToSpread = 7, 600/7 ≈ 85.71
        XCTAssertEqual(result.needed, Decimal(string: "185.71")!)
    }
}

// MARK: - calculateCategorySums (Integration)

final class CategorySumsIntegrationTests: XCTestCase {

    func testBasicCategorySumsAssembly() {
        let txs = [
            Transaction(
                id: "t1", accountName: "Checking", date: "2025-06-10",
                description: "Groceries", categoryName: "Food",
                userCategory: nil, amount: -200,
                balance: 0, currency: "DKK",
                cleared: true, nextMonth: false
            ),
            Transaction(
                id: "t2", accountName: "Checking", date: "2025-06-01",
                description: "Salary", categoryName: "Income",
                userCategory: nil, amount: 5000,
                balance: 0, currency: "DKK",
                cleared: true, nextMonth: false
            ),
        ]
        let allBudgets: [String: [String: Decimal]] = [
            "2025-06": ["Food": 500],
        ]

        let sums = BudgetCalculator.calculateCategorySums(
            transactions: txs,
            allBudgets: allBudgets,
            schedules: [],
            targets: [],
            inflowCategories: ["Income"],
            budgetStartDate: nil,
            month: "2025-06"
        )

        let food = sums.first { $0.category == "Food" }
        XCTAssertNotNil(food)
        XCTAssertEqual(food?.outflow, 200)
        XCTAssertEqual(food?.budget, 500)
        // balance = 0 rollover + (0 - 200) + 500 = 300
        XCTAssertEqual(food?.balance, 300)
        XCTAssertEqual(food?.available, 300)
        XCTAssertTrue(food?.allCleared ?? false)

        let income = sums.first { $0.category == "Income" }
        XCTAssertNotNil(income)
        XCTAssertEqual(income?.inflow, 5000)
    }

    func testCategorySumsWithRollover() {
        let txs = [
            Transaction(
                id: "t1", accountName: "Checking", date: "2025-05-15",
                description: "Groceries", categoryName: "Food",
                userCategory: nil, amount: -100,
                balance: 0, currency: "DKK",
                cleared: true, nextMonth: false
            ),
            Transaction(
                id: "t2", accountName: "Checking", date: "2025-06-15",
                description: "Groceries", categoryName: "Food",
                userCategory: nil, amount: -150,
                balance: 0, currency: "DKK",
                cleared: true, nextMonth: false
            ),
        ]
        let allBudgets: [String: [String: Decimal]] = [
            "2025-05": ["Food": 300],
            "2025-06": ["Food": 200],
        ]

        let sums = BudgetCalculator.calculateCategorySums(
            transactions: txs,
            allBudgets: allBudgets,
            schedules: [],
            targets: [],
            inflowCategories: [],
            budgetStartDate: nil,
            month: "2025-06"
        )

        let food = sums.first { $0.category == "Food" }
        XCTAssertNotNil(food)
        // May rollover: budget 300, outflow 100 -> balance 200 -> rollover 200
        XCTAssertEqual(food?.rollover, 200)
        // June: rollover 200 + (0 - 150) + budget 200 = 250
        XCTAssertEqual(food?.balance, 250)
        XCTAssertEqual(food?.available, 250)
    }

    func testCategorySumsWithScheduledDueAndTarget() {
        let txs = [
            Transaction(
                id: "t1", accountName: "Checking", date: "2025-06-15",
                description: "Groceries", categoryName: "Food",
                userCategory: nil, amount: -100,
                balance: 0, currency: "DKK",
                cleared: false, nextMonth: false
            ),
        ]
        let allBudgets: [String: [String: Decimal]] = [
            "2025-06": ["Food": 500],
        ]
        let schedules = [
            ScheduledTransaction(
                id: "s1", description: "Meal Plan", category: "Food",
                amount: -50, currency: "DKK",
                recurrence: .monthly(day: 15), nextDate: "2025-06-15",
                createdAt: "2025-01-01"
            ),
        ]
        let targets = [
            CategoryTarget(
                id: "tgt1", categoryName: "Food",
                targetAmount: 1200, targetDate: "2026-06",
                savedAmount: 0, createdAt: "2025-01-01",
                recurrence: nil
            ),
        ]

        let sums = BudgetCalculator.calculateCategorySums(
            transactions: txs,
            allBudgets: allBudgets,
            schedules: schedules,
            targets: targets,
            inflowCategories: [],
            budgetStartDate: nil,
            month: "2025-06"
        )

        let food = sums.first { $0.category == "Food" }
        XCTAssertNotNil(food)
        XCTAssertEqual(food?.scheduledDue, 50)
        XCTAssertEqual(food?.targetNeeded, 100) // 1200 / 12
        XCTAssertFalse(food?.allCleared ?? true)
    }

    func testCategorySumsFromBudgetOnlyCategory() {
        // A category with budget but no transactions still appears
        let allBudgets: [String: [String: Decimal]] = [
            "2025-06": ["Savings": 500],
        ]

        let sums = BudgetCalculator.calculateCategorySums(
            transactions: [],
            allBudgets: allBudgets,
            schedules: [],
            targets: [],
            inflowCategories: [],
            budgetStartDate: nil,
            month: "2025-06"
        )

        let savings = sums.first { $0.category == "Savings" }
        XCTAssertNotNil(savings)
        XCTAssertEqual(savings?.budget, 500)
        XCTAssertEqual(savings?.balance, 500)
        XCTAssertEqual(savings?.available, 500)
        XCTAssertTrue(savings?.allCleared ?? false) // no transactions -> allCleared
    }

    func testCategorySumsFromRolloverOnlyCategory() {
        // A category that only exists because of non-zero rollover
        let txs = [
            Transaction(
                id: "t1", accountName: "Checking", date: "2025-05-15",
                description: "Gift", categoryName: "Gifts",
                userCategory: nil, amount: 200,
                balance: 0, currency: "DKK",
                cleared: true, nextMonth: false
            ),
        ]
        let allBudgets: [String: [String: Decimal]] = [:]

        let sums = BudgetCalculator.calculateCategorySums(
            transactions: txs,
            allBudgets: allBudgets,
            schedules: [],
            targets: [],
            inflowCategories: [],
            budgetStartDate: nil,
            month: "2025-06"
        )

        let gifts = sums.first { $0.category == "Gifts" }
        XCTAssertNotNil(gifts)
        XCTAssertEqual(gifts?.rollover, 200)
        XCTAssertEqual(gifts?.available, 200)
    }
}
