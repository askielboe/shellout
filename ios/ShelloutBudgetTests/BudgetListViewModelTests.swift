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
        nextMonth: Bool = false
    ) -> Transaction {
        Transaction(
            id: id, accountName: "Checking", date: date,
            description: "Test", categoryName: category,
            userCategory: nil, amount: amount,
            balance: 100, currency: "DKK",
            cleared: false, nextMonth: nextMonth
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

    // MARK: - saveBudget

    func testSaveBudgetCallsServiceAndReloads() async {
        mock.budgetViewData = makeBudgetViewData()
        vm.selectedMonth = "2025-06"

        vm.saveBudget(category: "Food", amount: 500)
        // Let the Task run
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertEqual(mock.savedBudgets.count, 1)
        XCTAssertEqual(mock.savedBudgets[0].category, "Food")
        XCTAssertEqual(mock.savedBudgets[0].month, "2025-06")
        XCTAssertEqual(mock.savedBudgets[0].amount, 500)
        // loadData was called after save (fetch count > 0)
        XCTAssertTrue(mock.fetchedMonths.count >= 1)
    }

    func testSaveBudgetErrorSetsMutationError() async {
        mock.saveBudgetError = SyncError.serverError(statusCode: 500, body: "fail")

        vm.saveBudget(category: "Food", amount: 500)
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertNotNil(vm.mutationError)
        XCTAssertNil(vm.errorMessage, "Mutation errors should not replace page content")
    }

    // MARK: - deleteBudget

    func testDeleteBudgetCallsServiceAndReloads() async {
        mock.budgetViewData = makeBudgetViewData()
        vm.selectedMonth = "2025-06"

        vm.deleteBudget(category: "Food")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertEqual(mock.deletedBudgets.count, 1)
        XCTAssertEqual(mock.deletedBudgets[0].category, "Food")
        XCTAssertTrue(mock.fetchedMonths.count >= 1)
    }

    // MARK: - categorizeTransaction

    func testCategorizeTransactionTrimsWhitespace() async {
        vm.categorizeTransaction(transactionId: "tx1", category: "   ")
        try? await Task.sleep(for: .milliseconds(50))

        // Empty/whitespace-only should be rejected
        XCTAssertTrue(mock.categorizedTransactions.isEmpty)
    }

    func testCategorizeTransactionCallsService() async {
        mock.budgetViewData = makeBudgetViewData()

        vm.categorizeTransaction(transactionId: "tx1", category: "Food")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertEqual(mock.categorizedTransactions.count, 1)
        XCTAssertEqual(mock.categorizedTransactions[0].id, "tx1")
        XCTAssertEqual(mock.categorizedTransactions[0].category, "Food")
    }

    // MARK: - setTransactionCleared

    func testSetTransactionClearedErrorSetsMutationError() async {
        mock.updateClearedError = SyncError.serverError(statusCode: 500, body: "fail")

        vm.setTransactionCleared(transactionId: "tx1", cleared: true)
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertNotNil(vm.mutationError)
        XCTAssertNil(vm.errorMessage)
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
        // lastMonth is nil until async load completes
        XCTAssertNil(vm.editAssistiveOptions.lastMonth)
    }
}
