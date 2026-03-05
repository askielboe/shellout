import XCTest
@testable import ShelloutBudget

/// Tests for `BudgetListViewModel` business logic.
@MainActor
final class BudgetListViewModelTests: XCTestCase {
    private var mock: MockSyncService!
    private var vm: BudgetListViewModel!

    override func setUp() async throws {
        try await super.setUp()
        mock = MockSyncService()
        vm = BudgetListViewModel(syncService: mock)
    }

    // MARK: - Test helpers

    private func makeSum(
        category: String,
        rollover: Decimal = 0,
        inflow: Decimal = 0,
        outflow: Decimal = 0,
        budget: Decimal? = nil,
        avg12m: Decimal? = nil,
        needed: Decimal? = nil
    ) -> CategorySum {
        CategorySum(
            category: category,
            rollover: rollover,
            inflow: inflow,
            outflow: outflow,
            budget: budget,
            scheduledDue: 0,
            scheduledSavingsNeeded: needed ?? 0,
            scheduledSavingsAccumulated: 0,
            targetNeeded: 0,
            allCleared: true,
            avg12mSpending: avg12m
        )
    }

    private func makeTx(
        id: String = "1",
        date: String = "2025-06-15",
        category: String = "Food",
        amount: Decimal = -50,
        cleared: Bool = false,
        nextMonth: Bool = false
    ) -> Transaction {
        Transaction(
            id: id, accountName: "Checking", date: date,
            description: "Test", categoryName: category,
            userCategory: nil, amount: amount,
            balance: 100, currency: "DKK",
            cleared: cleared, nextMonth: nextMonth
        )
    }

    private func makeBudgetViewData(
        categorySums: [CategorySum] = [],
        categoryOrder: [String] = [],
        hiddenCategories: [String] = [],
        ignoredCategories: [String] = [],
        inflowCategories: [String] = [],
        transactions: [Transaction] = []
    ) -> BudgetViewData {
        BudgetViewData(
            categorySums: categorySums,
            categoryOrder: categoryOrder,
            hiddenCategories: hiddenCategories,
            ignoredCategories: ignoredCategories,
            inflowCategories: inflowCategories,
            transactions: transactions,
            budgetStartDate: nil
        )
    }

    // MARK: - loadData

    func testLoadDataPopulatesCategorySums() async {
        let sums = [makeSum(category: "Food", outflow: 50), makeSum(category: "Rent", outflow: 1000)]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            categoryOrder: ["Food", "Rent"]
        )

        await vm.performLoad()

        XCTAssertEqual(vm.categorySums.count, 2)
        XCTAssertEqual(vm.categorySums[0].category, "Food")
        XCTAssertEqual(vm.categorySums[1].category, "Rent")
    }

    func testLoadDataSetsAllCategories() async {
        let sums = [makeSum(category: "Food")]
        let txs = [makeTx(category: "Transport")]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            categoryOrder: ["Food", "=Headers", "Drinks"],
            transactions: txs
        )

        await vm.performLoad()

        XCTAssertTrue(vm.allCategories.contains("Food"))
        XCTAssertTrue(vm.allCategories.contains("Drinks"))
        XCTAssertTrue(vm.allCategories.contains("Transport"))
        // Headers (prefixed with =) should not be included
        XCTAssertFalse(vm.allCategories.contains("=Headers"))
        XCTAssertFalse(vm.allCategories.contains("Headers"))
    }

    func testLoadDataErrorSetsErrorMessage() async {
        mock.fetchError = SyncError.serverError(statusCode: 500, body: "fail")

        await vm.performLoad()

        XCTAssertNotNil(vm.errorMessage)
        XCTAssertTrue(vm.errorMessage!.contains("500"))
    }

    func testLoadDataClearsErrorOnSuccess() async {
        // First, set an error
        mock.fetchError = SyncError.serverError(statusCode: 500, body: "fail")
        await vm.performLoad()
        XCTAssertNotNil(vm.errorMessage)

        // Then succeed
        mock.fetchError = nil
        mock.budgetViewData = makeBudgetViewData()
        await vm.performLoad()

        XCTAssertNil(vm.errorMessage)
    }

    // MARK: - saveBudget (optimistic)

    func testSaveBudgetOptimisticallyUpdatesCategorySums() async {
        let sums = [makeSum(category: "Food", budget: nil)]
        mock.budgetViewData = makeBudgetViewData(categorySums: sums)
        await vm.performLoad()
        vm.selectedMonth = "2025-06"

        vm.saveBudget(category: "Food", amount: 500)

        // Budget should be updated optimistically before HTTP completes
        XCTAssertEqual(vm.categorySums.first(where: { $0.category == "Food" })?.budget, 500)
    }

    func testSaveBudgetCallsServiceAndReloads() async {
        let sums = [makeSum(category: "Food")]
        mock.budgetViewData = makeBudgetViewData(categorySums: sums)
        await vm.performLoad()
        vm.selectedMonth = "2025-06"

        vm.saveBudget(category: "Food", amount: 500)
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertEqual(mock.savedBudgets.count, 1)
        XCTAssertEqual(mock.savedBudgets[0].category, "Food")
        XCTAssertEqual(mock.savedBudgets[0].month, "2025-06")
        XCTAssertEqual(mock.savedBudgets[0].amount, 500)
        XCTAssertTrue(mock.fetchedMonths.count >= 1)
    }

    func testSaveBudgetErrorSetsMutationError() async {
        let sums = [makeSum(category: "Food", budget: 200)]
        mock.budgetViewData = makeBudgetViewData(categorySums: sums)
        await vm.performLoad()
        mock.saveBudgetError = SyncError.serverError(statusCode: 500, body: "fail")

        vm.saveBudget(category: "Food", amount: 500)
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertNotNil(vm.mutationError)
        // Should revert to original budget
        XCTAssertEqual(vm.categorySums.first(where: { $0.category == "Food" })?.budget, 200)
        XCTAssertNil(vm.errorMessage, "Mutation errors should not replace page content")
    }

    // MARK: - deleteBudget (optimistic)

    func testDeleteBudgetOptimisticallyNullsBudget() async {
        let sums = [makeSum(category: "Food", budget: 500)]
        mock.budgetViewData = makeBudgetViewData(categorySums: sums)
        await vm.performLoad()

        vm.deleteBudget(category: "Food")

        XCTAssertNil(vm.categorySums.first(where: { $0.category == "Food" })?.budget)
    }

    func testDeleteBudgetCallsServiceAndReloads() async {
        let sums = [makeSum(category: "Food", budget: 500)]
        mock.budgetViewData = makeBudgetViewData(categorySums: sums)
        await vm.performLoad()
        vm.selectedMonth = "2025-06"

        vm.deleteBudget(category: "Food")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertEqual(mock.deletedBudgets.count, 1)
        XCTAssertEqual(mock.deletedBudgets[0].category, "Food")
        XCTAssertTrue(mock.fetchedMonths.count >= 1)
    }

    // MARK: - categorizeTransaction (optimistic)

    func testCategorizeTransactionTrimsWhitespace() async {
        vm.categorizeTransaction(transactionId: "tx1", category: "   ")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertTrue(mock.categorizedTransactions.isEmpty)
    }

    func testCategorizeTransactionOptimisticallyUpdatesLocal() async {
        let txs = [makeTx(id: "tx1", category: "Uncategorized")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.categorizeTransaction(transactionId: "tx1", category: "Food")

        // Optimistic: local state updated immediately
        XCTAssertEqual(vm.transactions.first(where: { $0.id == "tx1" })?.userCategory, "Food")
        XCTAssertTrue(vm.transactions.first(where: { $0.id == "tx1" })?.cleared ?? false)
    }

    func testCategorizeTransactionCallsService() async {
        let txs = [makeTx(id: "tx1", category: "Uncategorized")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.categorizeTransaction(transactionId: "tx1", category: "Food")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertEqual(mock.categorizedTransactions.count, 1)
        XCTAssertEqual(mock.categorizedTransactions[0].id, "tx1")
        XCTAssertEqual(mock.categorizedTransactions[0].category, "Food")
    }

    func testCategorizeTransactionRevertsOnError() async {
        let txs = [makeTx(id: "tx1", category: "Uncategorized")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()
        mock.updateCategoryError = SyncError.serverError(statusCode: 500, body: "fail")

        vm.categorizeTransaction(transactionId: "tx1", category: "Food")
        try? await Task.sleep(for: .milliseconds(50))

        // Should revert
        XCTAssertNil(vm.transactions.first(where: { $0.id == "tx1" })?.userCategory)
        XCTAssertNotNil(vm.mutationError)
    }

    // MARK: - setTransactionCleared (optimistic)

    func testSetClearedOptimisticallyUpdatesLocal() async {
        let txs = [makeTx(id: "tx1", cleared: false)]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.setTransactionCleared(transactionId: "tx1", cleared: true)

        XCTAssertTrue(vm.transactions.first(where: { $0.id == "tx1" })?.cleared ?? false)
    }

    func testSetClearedRevertsOnError() async {
        let txs = [makeTx(id: "tx1", cleared: false)]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()
        mock.updateClearedError = SyncError.serverError(statusCode: 500, body: "fail")

        vm.setTransactionCleared(transactionId: "tx1", cleared: true)
        try? await Task.sleep(for: .milliseconds(50))

        // Should revert
        XCTAssertFalse(vm.transactions.first(where: { $0.id == "tx1" })?.cleared ?? true)
        XCTAssertNotNil(vm.mutationError)
        XCTAssertNil(vm.errorMessage)
    }

    // MARK: - Multi-select

    func testToggleSelection() {
        vm.toggleSelection("tx1")
        XCTAssertTrue(vm.selectedTransactionIds.contains("tx1"))

        vm.toggleSelection("tx1")
        XCTAssertFalse(vm.selectedTransactionIds.contains("tx1"))
    }

    func testExitSelectModeClearsSelection() {
        vm.isSelectMode = true
        vm.selectedTransactionIds = ["tx1", "tx2"]

        vm.exitSelectMode()

        XCTAssertFalse(vm.isSelectMode)
        XCTAssertTrue(vm.selectedTransactionIds.isEmpty)
    }

    func testBulkSetClearedOptimisticallyUpdates() async {
        let txs = [makeTx(id: "tx1", cleared: false), makeTx(id: "tx2", cleared: false)]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.isSelectMode = true
        vm.selectedTransactionIds = ["tx1", "tx2"]
        vm.bulkSetCleared(cleared: true)

        // Optimistic: both updated
        XCTAssertTrue(vm.transactions.first(where: { $0.id == "tx1" })?.cleared ?? false)
        XCTAssertTrue(vm.transactions.first(where: { $0.id == "tx2" })?.cleared ?? false)
        // Select mode exited
        XCTAssertFalse(vm.isSelectMode)
        XCTAssertTrue(vm.selectedTransactionIds.isEmpty)
    }

    // MARK: - sections

    func testSectionsGroupedByHeaders() async {
        let sums = [
            makeSum(category: "Food"),
            makeSum(category: "Rent"),
            makeSum(category: "Fun"),
        ]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            categoryOrder: ["=Essentials", "Food", "Rent", "=Leisure", "Fun"]
        )

        await vm.performLoad()

        let sections = vm.sections
        XCTAssertEqual(sections.count, 2)
        XCTAssertEqual(sections[0].header, "Essentials")
        XCTAssertEqual(sections[0].items.count, 2)
        XCTAssertEqual(sections[1].header, "Leisure")
        XCTAssertEqual(sections[1].items.count, 1)
    }

    func testSectionsExcludesHiddenCategories() async {
        let sums = [
            makeSum(category: "Food"),
            makeSum(category: "Hidden"),
        ]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            categoryOrder: ["=All", "Food", "Hidden"],
            hiddenCategories: ["Hidden"]
        )

        await vm.performLoad()

        let sections = vm.sections
        let allItems = sections.flatMap { $0.items }
        XCTAssertFalse(allItems.contains(where: { $0.category == "Hidden" }))
    }

    func testUnplacedCategoriesInOtherSection() async {
        let sums = [
            makeSum(category: "Food"),
            makeSum(category: "Unplaced"),
        ]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            categoryOrder: ["=Main", "Food"]
        )

        await vm.performLoad()

        let sections = vm.sections
        XCTAssertEqual(sections.last?.header, "Other")
        XCTAssertTrue(sections.last!.items.contains(where: { $0.category == "Unplaced" }))
    }

    // MARK: - Month navigation

    func testMonthNavigationChangesMonth() async {
        mock.budgetViewData = makeBudgetViewData()
        vm.selectedMonth = "2025-06"

        vm.previousMonth()
        XCTAssertEqual(vm.selectedMonth, "2025-05")

        vm.nextMonth()
        XCTAssertEqual(vm.selectedMonth, "2025-06")
    }

    func testMonthNavigationDecemberOverflow() {
        vm.selectedMonth = "2025-12"
        vm.nextMonth()
        XCTAssertEqual(vm.selectedMonth, "2026-01")
    }

    func testMonthNavigationJanuaryUnderflow() {
        vm.selectedMonth = "2025-01"
        vm.previousMonth()
        XCTAssertEqual(vm.selectedMonth, "2024-12")
    }

    // MARK: - transactionsForCategory

    func testTransactionsFilteredByCategory() async {
        // Server already filters by month; client only filters by category
        let txFood = makeTx(id: "1", date: "2025-06-15", category: "Food")
        let txRent = makeTx(id: "2", date: "2025-06-20", category: "Rent")
        let txFood2 = makeTx(id: "3", date: "2025-06-10", category: "Food")

        mock.budgetViewData = makeBudgetViewData(
            transactions: [txFood, txRent, txFood2]
        )

        vm.selectedMonth = "2025-06"
        await vm.performLoad()

        let filtered = vm.transactionsForCategory("Food")
        XCTAssertEqual(filtered.count, 2)
        // Sorted by date descending
        XCTAssertEqual(filtered[0].id, "1")
        XCTAssertEqual(filtered[1].id, "3")

        let rentFiltered = vm.transactionsForCategory("Rent")
        XCTAssertEqual(rentFiltered.count, 1)
        XCTAssertEqual(rentFiltered[0].id, "2")
    }

    // MARK: - beginEditBudget

    func testBeginEditBudgetSetsOptionsImmediately() async {
        let sums = [makeSum(category: "Food", budget: 500, avg12m: 300)]
        mock.budgetViewData = makeBudgetViewData(categorySums: sums)

        await vm.performLoad()
        vm.beginEditBudget(category: "Food")

        XCTAssertEqual(vm.editingCategory, "Food")
        XCTAssertEqual(vm.editBudgetText, "500")
        XCTAssertEqual(vm.editAssistiveOptions.avg12Months, 300)
        // lastMonth not yet loaded
        XCTAssertFalse(vm.editAssistiveOptions.lastMonthLoaded)
    }

    // MARK: - Month Statistics

    func testTotalIncomeOnlySumsInflowCategories() async {
        let sums = [
            makeSum(category: "Salary", inflow: 5000, outflow: 0),
            makeSum(category: "Food", inflow: 0, outflow: 200),
            makeSum(category: "Interest", inflow: 50, outflow: 0),
        ]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            inflowCategories: ["Salary", "Interest"]
        )
        await vm.performLoad()

        XCTAssertEqual(vm.totalIncome, 5050)
    }

    func testTotalActivityOnlySumsNonInflowCategories() async {
        let sums = [
            makeSum(category: "Salary", inflow: 5000, outflow: 0),
            makeSum(category: "Food", inflow: 0, outflow: 200),
            makeSum(category: "Rent", inflow: 0, outflow: 1000),
        ]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            inflowCategories: ["Salary"]
        )
        await vm.performLoad()

        // Activity = Food net (-200) + Rent net (-1000) = -1200
        XCTAssertEqual(vm.totalActivity, -1200)
    }

    func testTotalNetIsSumOfIncomeAndActivity() async {
        let sums = [
            makeSum(category: "Salary", inflow: 5000, outflow: 0),
            makeSum(category: "Food", inflow: 0, outflow: 200),
        ]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            inflowCategories: ["Salary"]
        )
        await vm.performLoad()

        // Net = 5000 + (-200) = 4800
        XCTAssertEqual(vm.totalNet, 4800)
    }

    func testTotalBudgetOnlySumsNonInflowBudgets() async {
        let sums = [
            makeSum(category: "Salary", inflow: 5000, budget: nil),
            makeSum(category: "Food", budget: 300),
            makeSum(category: "Rent", budget: 1200),
        ]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            inflowCategories: ["Salary"]
        )
        await vm.performLoad()

        XCTAssertEqual(vm.totalBudget, 1500)
    }

    func testBudgetDiffIsIncomeMinusBudget() async {
        let sums = [
            makeSum(category: "Salary", inflow: 5000),
            makeSum(category: "Food", budget: 300),
            makeSum(category: "Rent", budget: 1200),
        ]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            inflowCategories: ["Salary"]
        )
        await vm.performLoad()

        // budgetDiff = 5000 - 1500 = 3500
        XCTAssertEqual(vm.budgetDiff, 3500)
    }

    func testTotalAvailableOnlySumsPositiveValues() async {
        let sums = [
            makeSum(category: "Food", rollover: 0, inflow: 0, outflow: 200, budget: 300),
            // available = 300 + (0 - 200) + 0 = 100 (positive)
            makeSum(category: "Fun", rollover: 0, inflow: 0, outflow: 500, budget: 100),
            // available = 100 + (0 - 500) + 0 = -400 (negative, excluded)
        ]
        mock.budgetViewData = makeBudgetViewData(categorySums: sums)
        await vm.performLoad()

        XCTAssertEqual(vm.totalAvailable, 100)
    }

    func testIgnoredCategoriesExcludedFromAllStats() async {
        let sums = [
            makeSum(category: "Salary", inflow: 5000),
            makeSum(category: "IgnoredIncome", inflow: 999),
            makeSum(category: "Food", outflow: 200, budget: 300),
            makeSum(category: "IgnoredSpend", outflow: 888, budget: 888),
        ]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            inflowCategories: ["Salary", "IgnoredIncome"],
            ignoredCategories: ["IgnoredIncome", "IgnoredSpend"]
        )
        await vm.performLoad()

        XCTAssertEqual(vm.totalIncome, 5000)
        XCTAssertEqual(vm.totalActivity, -200)
        XCTAssertEqual(vm.totalBudget, 300)
    }

    func testEmptyCategorySumsReturnsZeros() {
        XCTAssertEqual(vm.totalIncome, Decimal.zero)
        XCTAssertEqual(vm.totalActivity, Decimal.zero)
        XCTAssertEqual(vm.totalNet, Decimal.zero)
        XCTAssertEqual(vm.totalBudget, Decimal.zero)
        XCTAssertEqual(vm.budgetDiff, Decimal.zero)
        XCTAssertEqual(vm.totalAvailable, Decimal.zero)
        XCTAssertEqual(vm.totalObligations, Decimal.zero)
        XCTAssertFalse(vm.hasBudgets)
    }

    func testHasBudgetsTrueWhenBudgetsExist() async {
        let sums = [
            makeSum(category: "Food", budget: 300),
            makeSum(category: "Fun", budget: nil),
        ]
        mock.budgetViewData = makeBudgetViewData(categorySums: sums)
        await vm.performLoad()

        XCTAssertTrue(vm.hasBudgets)
    }

    func testHasBudgetsFalseWhenNoBudgets() async {
        let sums = [
            makeSum(category: "Food", budget: nil),
            makeSum(category: "Fun", budget: nil),
        ]
        mock.budgetViewData = makeBudgetViewData(categorySums: sums)
        await vm.performLoad()

        XCTAssertFalse(vm.hasBudgets)
    }

    func testTotalObligationsSumsNonInflowObligations() async {
        let sums = [
            makeSum(category: "Salary", inflow: 5000),
            CategorySum(
                category: "Rent", rollover: 0, inflow: 0, outflow: 0,
                budget: nil, scheduledDue: 100, scheduledSavingsNeeded: 50,
                scheduledSavingsAccumulated: 25, targetNeeded: 75,
                allCleared: true, avg12mSpending: nil
            ),
        ]
        mock.budgetViewData = makeBudgetViewData(
            categorySums: sums,
            inflowCategories: ["Salary"]
        )
        await vm.performLoad()

        // Rent obligations = 100 + 50 + 25 + 75 = 250
        XCTAssertEqual(vm.totalObligations, 250)
    }
}
