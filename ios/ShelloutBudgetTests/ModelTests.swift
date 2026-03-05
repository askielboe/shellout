import XCTest
@testable import ShelloutBudget

final class TransactionTests: XCTestCase {

    // MARK: - Test helpers

    private func makeTx(
        date: String = "2025-06-15",
        categoryName: String = "Food",
        userCategory: String? = nil,
        amount: Decimal = -50,
        cleared: Bool = false,
        nextMonth: Bool = false
    ) -> Transaction {
        Transaction(
            id: "1", accountName: "Checking", date: date,
            description: "Test", categoryName: categoryName,
            userCategory: userCategory, amount: amount,
            balance: 100, currency: "DKK",
            cleared: cleared, nextMonth: nextMonth
        )
    }

    // MARK: - displayCategory

    func testDisplayCategoryPrefersUserCategory() {
        let tx = makeTx(categoryName: "original", userCategory: "custom")
        XCTAssertEqual(tx.displayCategory, "custom")
    }

    func testDisplayCategoryFallsBackToCategoryName() {
        let tx = makeTx(categoryName: "original", userCategory: nil)
        XCTAssertEqual(tx.displayCategory, "original")
    }

    // MARK: - effectiveMonth

    func testEffectiveMonthNormal() {
        let tx = makeTx(date: "2025-06-15")
        XCTAssertEqual(tx.effectiveMonth, "2025-06")
    }

    func testEffectiveMonthNextMonth() {
        let tx = makeTx(date: "2025-06-15", nextMonth: true)
        XCTAssertEqual(tx.effectiveMonth, "2025-07")
    }

    func testEffectiveMonthDecemberOverflow() {
        let tx = makeTx(date: "2025-12-15", nextMonth: true)
        XCTAssertEqual(tx.effectiveMonth, "2026-01")
    }

    func testEffectiveMonthNovemberToDecember() {
        let tx = makeTx(date: "2025-11-15", nextMonth: true)
        XCTAssertEqual(tx.effectiveMonth, "2025-12")
    }

    // MARK: - isOnOrAfter

    func testIsOnOrAfterNilAlwaysTrue() {
        let tx = makeTx(date: "2020-01-01")
        XCTAssertTrue(tx.isOnOrAfter(budgetStartDate: nil))
    }

    func testIsOnOrAfterBeforeCutoff() {
        let tx = makeTx(date: "2024-12-31")
        XCTAssertFalse(tx.isOnOrAfter(budgetStartDate: "2025-01-01"))
    }

    func testIsOnOrAfterOnCutoff() {
        let tx = makeTx(date: "2025-01-01")
        XCTAssertTrue(tx.isOnOrAfter(budgetStartDate: "2025-01-01"))
    }

    func testIsOnOrAfterAfterCutoff() {
        let tx = makeTx(date: "2025-06-15")
        XCTAssertTrue(tx.isOnOrAfter(budgetStartDate: "2025-01-01"))
    }

    func testIsOnOrAfterNextMonthBeforeCutoff() {
        // Date is Dec 2024 but nextMonth pushes it to Jan 2025
        let tx = makeTx(date: "2024-12-31", nextMonth: true)
        XCTAssertTrue(tx.isOnOrAfter(budgetStartDate: "2025-01-01"))
    }

    func testIsOnOrAfterNextMonthStillBeforeCutoff() {
        // Date is Nov 2024, nextMonth pushes to Dec 2024, still before Jan 2025
        let tx = makeTx(date: "2024-11-30", nextMonth: true)
        XCTAssertFalse(tx.isOnOrAfter(budgetStartDate: "2025-01-01"))
    }

    // MARK: - Copy helpers

    func testWithUserCategorySetsFieldAndCleared() {
        let tx = makeTx(categoryName: "Original", userCategory: nil, cleared: false)
        let copy = tx.withUserCategory("NewCat")
        XCTAssertEqual(copy.userCategory, "NewCat")
        XCTAssertTrue(copy.cleared)
        // Other fields preserved
        XCTAssertEqual(copy.id, tx.id)
        XCTAssertEqual(copy.amount, tx.amount)
        XCTAssertEqual(copy.categoryName, "Original")
    }

    func testWithClearedPreservesOtherFields() {
        let tx = makeTx(categoryName: "Food", userCategory: "Custom", cleared: false)
        let copy = tx.withCleared(true)
        XCTAssertTrue(copy.cleared)
        XCTAssertEqual(copy.userCategory, "Custom")
        XCTAssertEqual(copy.categoryName, "Food")
        XCTAssertEqual(copy.id, tx.id)
    }

    func testWithNotesPreservesOtherFields() {
        let tx = makeTx(categoryName: "Food", userCategory: "Custom", cleared: true)
        let copy = tx.withNotes("A note")
        XCTAssertEqual(copy.notes, "A note")
        XCTAssertEqual(copy.userCategory, "Custom")
        XCTAssertEqual(copy.categoryName, "Food")
        XCTAssertTrue(copy.cleared)
        XCTAssertEqual(copy.id, tx.id)
    }

    func testWithNotesNilClearsNote() {
        let tx = Transaction(
            id: "1", accountName: "Checking", date: "2025-06-15",
            description: "Test", categoryName: "Food",
            userCategory: nil, amount: -50,
            balance: 100, currency: "DKK",
            cleared: false, nextMonth: false,
            notes: "Existing note"
        )
        let copy = tx.withNotes(nil)
        XCTAssertNil(copy.notes)
    }
}

// MARK: - Recurrence Tests

final class RecurrenceTests: XCTestCase {

    func testFromDBStringBasicCases() {
        XCTAssertEqual(Recurrence.fromDBString("once"), .once)
        XCTAssertEqual(Recurrence.fromDBString("weekly"), .weekly)
        XCTAssertEqual(Recurrence.fromDBString("biweekly"), .biweekly)
        XCTAssertEqual(Recurrence.fromDBString("monthly_last"), .monthlyLast)
        XCTAssertEqual(Recurrence.fromDBString("bimonthly"), .bimonthly)
        XCTAssertEqual(Recurrence.fromDBString("quarterly"), .quarterly)
        XCTAssertEqual(Recurrence.fromDBString("semiannual"), .semiannual)
        XCTAssertEqual(Recurrence.fromDBString("yearly"), .yearly)
    }

    func testFromDBStringMonthlyWithDay() {
        XCTAssertEqual(Recurrence.fromDBString("monthly_15"), .monthly(day: 15))
        XCTAssertEqual(Recurrence.fromDBString("monthly_1"), .monthly(day: 1))
        XCTAssertEqual(Recurrence.fromDBString("monthly_31"), .monthly(day: 31))
    }

    func testFromDBStringInvalid() {
        XCTAssertNil(Recurrence.fromDBString("invalid"))
        XCTAssertNil(Recurrence.fromDBString(""))
        XCTAssertNil(Recurrence.fromDBString("Once"))  // case sensitive
        XCTAssertNil(Recurrence.fromDBString("monthly_"))
        XCTAssertNil(Recurrence.fromDBString("monthly_abc"))
    }

    func testOccurrencesPerMonth() {
        XCTAssertEqual(Recurrence.once.occurrencesPerMonth, 0)
        XCTAssertEqual(Recurrence.monthly(day: 1).occurrencesPerMonth, 1)
        XCTAssertEqual(Recurrence.monthlyLast.occurrencesPerMonth, 1)
        XCTAssertEqual(Recurrence.bimonthly.occurrencesPerMonth, Decimal(1) / Decimal(2))
        XCTAssertEqual(Recurrence.quarterly.occurrencesPerMonth, Decimal(1) / Decimal(3))
        XCTAssertEqual(Recurrence.semiannual.occurrencesPerMonth, Decimal(1) / Decimal(6))
        XCTAssertEqual(Recurrence.yearly.occurrencesPerMonth, Decimal(1) / Decimal(12))
        XCTAssertEqual(Recurrence.weekly.occurrencesPerMonth, Decimal(52) / Decimal(12))
        XCTAssertEqual(Recurrence.biweekly.occurrencesPerMonth, Decimal(26) / Decimal(12))
    }

    func testDisplayText() {
        XCTAssertEqual(Recurrence.once.displayText, "Once")
        XCTAssertEqual(Recurrence.weekly.displayText, "Weekly")
        XCTAssertEqual(Recurrence.biweekly.displayText, "Every 2 weeks")
        XCTAssertEqual(Recurrence.monthly(day: 15).displayText, "Monthly")
        XCTAssertEqual(Recurrence.monthlyLast.displayText, "Monthly (last)")
        XCTAssertEqual(Recurrence.bimonthly.displayText, "Every 2 months")
        XCTAssertEqual(Recurrence.quarterly.displayText, "Every 3 months")
        XCTAssertEqual(Recurrence.semiannual.displayText, "Every 6 months")
        XCTAssertEqual(Recurrence.yearly.displayText, "Yearly")
    }
}

// MARK: - CategorySum Tests

final class CategorySumTests: XCTestCase {

    private func makeSum(
        rollover: Decimal = 0,
        inflow: Decimal = 0,
        outflow: Decimal = 0,
        budget: Decimal? = nil,
        scheduledDue: Decimal = 0,
        scheduledSavingsNeeded: Decimal = 0,
        scheduledSavingsAccumulated: Decimal = 0,
        targetNeeded: Decimal = 0
    ) -> CategorySum {
        CategorySum(
            category: "Test", rollover: rollover,
            inflow: inflow, outflow: outflow,
            budget: budget, scheduledDue: scheduledDue,
            scheduledSavingsNeeded: scheduledSavingsNeeded,
            scheduledSavingsAccumulated: scheduledSavingsAccumulated,
            targetNeeded: targetNeeded, allCleared: true,
            avg12mSpending: nil
        )
    }

    func testNet() {
        let sum = makeSum(inflow: 100, outflow: 60)
        XCTAssertEqual(sum.net, 40)
    }

    func testNetNegative() {
        let sum = makeSum(inflow: 20, outflow: 80)
        XCTAssertEqual(sum.net, -60)
    }

    func testBalance() {
        let sum = makeSum(rollover: 50, inflow: 100, outflow: 60, budget: 200)
        // balance = 50 + (100 - 60) + 200 = 290
        XCTAssertEqual(sum.balance, 290)
    }

    func testBalanceNoBudget() {
        let sum = makeSum(rollover: 50, inflow: 100, outflow: 60)
        // balance = 50 + (100 - 60) + 0 = 90
        XCTAssertEqual(sum.balance, 90)
    }

    func testObligations() {
        let sum = makeSum(
            scheduledDue: 100,
            scheduledSavingsNeeded: 50,
            scheduledSavingsAccumulated: 25,
            targetNeeded: 75
        )
        XCTAssertEqual(sum.obligations, 250)
    }

    func testNeededForUncoveredScheduledDue() {
        // availableForDue = 40, scheduledDue = 100 => uncoveredDue = 60
        let sum = makeSum(rollover: 10, inflow: 50, outflow: 20, scheduledDue: 100)
        XCTAssertEqual(sum.needed, 60)
    }

    func testNeededUsesMaxOfDueAndSavingsRequirement() {
        // uncoveredDue = 100, neededForSavings = 80 => needed = 100
        let sum = makeSum(
            rollover: 20,
            inflow: 0,
            outflow: 0,
            scheduledDue: 120,
            scheduledSavingsNeeded: 50,
            targetNeeded: 30
        )
        XCTAssertEqual(sum.needed, 100)
    }

    func testNeededNegativeActivityIncreasesSavingsNeed() {
        // net = -50, savingsNeed = 100 => neededForSavings = 150
        let sum = makeSum(outflow: 50, scheduledSavingsNeeded: 100)
        XCTAssertEqual(sum.needed, 150)
    }

    func testNeededZeroWhenCovered() {
        // availableForDue covers due and net covers savings need.
        let sum = makeSum(rollover: 50, inflow: 60, outflow: 10, scheduledDue: 40, targetNeeded: 25)
        XCTAssertEqual(sum.needed, 0)
    }

    func testAvailablePositive() {
        // balance = 0 + 0 - 0 + 500 = 500, obligations = 100
        let sum = makeSum(budget: 500, scheduledDue: 100)
        XCTAssertEqual(sum.available, 400)
    }

    func testAvailableNegativeBalance() {
        // balance = 0 + 0 - 100 + 0 = -100 (negative balance returns balance itself)
        let sum = makeSum(outflow: 100)
        XCTAssertEqual(sum.available, -100)
    }

    func testAvailableClampsToZero() {
        // balance = 0 + 0 - 0 + 50 = 50, obligations = 200 -> max(50-200, 0) = 0
        let sum = makeSum(budget: 50, scheduledDue: 200)
        XCTAssertEqual(sum.available, 0)
    }

    func testAvailableNoObligations() {
        let sum = makeSum(rollover: 100, inflow: 50)
        // balance = 100 + 50 = 150, obligations = 0
        XCTAssertEqual(sum.available, 150)
    }

    // MARK: - Copy helpers

    func testWithBudgetSetsAmount() {
        let sum = makeSum(budget: nil)
        let copy = sum.withBudget(500)
        XCTAssertEqual(copy.budget, 500)
        XCTAssertEqual(copy.category, sum.category)
        XCTAssertEqual(copy.rollover, sum.rollover)
    }

    func testWithBudgetNilClearsBudget() {
        let sum = makeSum(budget: 500)
        let copy = sum.withBudget(nil)
        XCTAssertNil(copy.budget)
    }
}

// MARK: - Recurrence Codable Tests

final class RecurrenceCodableTests: XCTestCase {

    func testDecodeSimpleVariants() throws {
        let cases: [(String, Recurrence)] = [
            ("\"Once\"", .once),
            ("\"Weekly\"", .weekly),
            ("\"Biweekly\"", .biweekly),
            ("\"MonthlyLast\"", .monthlyLast),
            ("\"Bimonthly\"", .bimonthly),
            ("\"Quarterly\"", .quarterly),
            ("\"Semiannual\"", .semiannual),
            ("\"Yearly\"", .yearly),
        ]
        for (json, expected) in cases {
            let data = json.data(using: .utf8)!
            let result = try JSONDecoder().decode(Recurrence.self, from: data)
            XCTAssertEqual(result, expected, "Failed for JSON: \(json)")
        }
    }

    func testDecodeMonthlyWithDay() throws {
        let json = "{\"Monthly\": 15}".data(using: .utf8)!
        let result = try JSONDecoder().decode(Recurrence.self, from: json)
        XCTAssertEqual(result, .monthly(day: 15))
    }

    func testEncodeSimpleVariant() throws {
        let data = try JSONEncoder().encode(Recurrence.weekly)
        let str = String(data: data, encoding: .utf8)!
        XCTAssertEqual(str, "\"Weekly\"")
    }

    func testEncodeMonthlyWithDay() throws {
        let data = try JSONEncoder().encode(Recurrence.monthly(day: 25))
        let str = String(data: data, encoding: .utf8)!
        XCTAssertEqual(str, "{\"Monthly\":25}")
    }

    func testRoundTrip() throws {
        let allCases: [Recurrence] = [
            .once, .weekly, .biweekly, .monthly(day: 1), .monthly(day: 31),
            .monthlyLast, .bimonthly, .quarterly, .semiannual, .yearly,
        ]
        let encoder = JSONEncoder()
        let decoder = JSONDecoder()
        for recurrence in allCases {
            let data = try encoder.encode(recurrence)
            let decoded = try decoder.decode(Recurrence.self, from: data)
            XCTAssertEqual(decoded, recurrence, "Round-trip failed for \(recurrence)")
        }
    }
}

// MARK: - ScheduledTransaction Codable Tests

final class ScheduledTransactionCodableTests: XCTestCase {

    func testDecodeFromServerJSON() throws {
        let json = """
        {
            "id": "sched-1",
            "description": "Rent",
            "category": "Housing",
            "amount": "-1200.00",
            "currency": "DKK",
            "recurrence": {"Monthly": 1},
            "next_date": "2026-04-01",
            "created_at": "2026-01-15"
        }
        """.data(using: .utf8)!
        let schedule = try JSONDecoder().decode(ScheduledTransaction.self, from: json)
        XCTAssertEqual(schedule.id, "sched-1")
        XCTAssertEqual(schedule.description, "Rent")
        XCTAssertEqual(schedule.category, "Housing")
        XCTAssertEqual(schedule.amount, Decimal(string: "-1200.00"))
        XCTAssertEqual(schedule.currency, "DKK")
        XCTAssertEqual(schedule.recurrence, .monthly(day: 1))
        XCTAssertEqual(schedule.nextDate, "2026-04-01")
        XCTAssertEqual(schedule.createdAt, "2026-01-15")
    }

    func testEncodeProducesStringDecimal() throws {
        let schedule = ScheduledTransaction(
            id: "s1", description: "Test", category: "Cat",
            amount: -500, currency: "DKK",
            recurrence: .weekly, nextDate: "2026-03-10", createdAt: "2026-01-01"
        )
        let data = try JSONEncoder().encode(schedule)
        let dict = try JSONSerialization.jsonObject(with: data) as! [String: Any]
        // Amount should be a string, not a number
        XCTAssertTrue(dict["amount"] is String, "amount should be string-encoded")
        XCTAssertEqual(dict["amount"] as? String, "-500")
    }
}

// MARK: - RecurringSuggestion Codable Tests

final class RecurringSuggestionCodableTests: XCTestCase {

    func testDecodeFromServerJSON() throws {
        let json = """
        {
            "id": "suggest-1",
            "description": "Netflix",
            "category": "Entertainment",
            "mean_amount": "-99.00",
            "amount_variance_pct": 0.5,
            "recurrence": {"Monthly": 15},
            "next_date": "2026-04-15",
            "confidence": 85
        }
        """.data(using: .utf8)!
        let suggestion = try JSONDecoder().decode(RecurringSuggestion.self, from: json)
        XCTAssertEqual(suggestion.id, "suggest-1")
        XCTAssertEqual(suggestion.description, "Netflix")
        XCTAssertEqual(suggestion.meanAmount, Decimal(string: "-99.00"))
        XCTAssertEqual(suggestion.amountVariancePct, 0.5)
        XCTAssertEqual(suggestion.recurrence, .monthly(day: 15))
        XCTAssertEqual(suggestion.confidence, 85)
    }
}

// MARK: - calculateNextDate Tests

final class CalculateNextDateTests: XCTestCase {

    func testOnceReturnsNil() {
        XCTAssertNil(calculateNextDate(after: "2026-03-15", recurrence: .once))
    }

    func testWeekly() {
        XCTAssertEqual(calculateNextDate(after: "2026-03-01", recurrence: .weekly), "2026-03-08")
    }

    func testBiweekly() {
        XCTAssertEqual(calculateNextDate(after: "2026-03-01", recurrence: .biweekly), "2026-03-15")
    }

    func testMonthlyWithDay() {
        XCTAssertEqual(
            calculateNextDate(after: "2026-03-15", recurrence: .monthly(day: 15)),
            "2026-04-15"
        )
    }

    func testMonthlyDay31InShortMonth() {
        // April has 30 days, so day 31 should clamp to 30
        let result = calculateNextDate(after: "2026-03-31", recurrence: .monthly(day: 31))
        XCTAssertEqual(result, "2026-04-30")
    }

    func testQuarterly() {
        XCTAssertEqual(calculateNextDate(after: "2026-01-15", recurrence: .quarterly), "2026-04-15")
    }

    func testYearly() {
        XCTAssertEqual(calculateNextDate(after: "2026-03-15", recurrence: .yearly), "2027-03-15")
    }
}
