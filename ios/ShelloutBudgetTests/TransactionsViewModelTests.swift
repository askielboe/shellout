import XCTest
@testable import ShelloutBudget

/// Tests for `TransactionsViewModel` business logic.
@MainActor
final class TransactionsViewModelTests: XCTestCase {
    private var mock: MockSyncService!
    private var vm: TransactionsViewModel!

    override func setUp() async throws {
        try await super.setUp()
        mock = MockSyncService()
        vm = TransactionsViewModel(syncService: mock)
    }

    // MARK: - Test helpers

    private func makeTx(
        id: String = "1",
        date: String = "2025-06-15",
        description: String = "Test",
        category: String = "Food",
        userCategory: String? = nil,
        account: String = "Checking",
        amount: Decimal = -50,
        currency: String = "DKK",
        cleared: Bool = false,
        nextMonth: Bool = false
    ) -> Transaction {
        Transaction(
            id: id, accountName: account, date: date,
            description: description, categoryName: category,
            userCategory: userCategory, amount: amount,
            balance: 100, currency: currency,
            cleared: cleared, nextMonth: nextMonth
        )
    }

    private func makeBudgetViewData(transactions: [Transaction] = []) -> BudgetViewData {
        BudgetViewData(
            categorySums: [],
            categoryOrder: [],
            hiddenCategories: [],
            ignoredCategories: [],
            inflowCategories: [],
            transactions: transactions,
            budgetStartDate: nil
        )
    }

    // MARK: - loadData

    func testLoadDataPopulatesTransactions() async {
        let txs = [makeTx(id: "1"), makeTx(id: "2")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)

        await vm.performLoad()

        XCTAssertEqual(vm.transactions.count, 2)
    }

    func testLoadDataSetsAllCategories() async {
        let txs = [
            makeTx(id: "1", category: "Food"),
            makeTx(id: "2", category: "Transport"),
            makeTx(id: "3", category: "Food"),  // duplicate
        ]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)

        await vm.performLoad()

        XCTAssertEqual(vm.allCategories.count, 2)
        XCTAssertTrue(vm.allCategories.contains("Food"))
        XCTAssertTrue(vm.allCategories.contains("Transport"))
    }

    func testLoadDataErrorSetsErrorMessage() async {
        mock.fetchError = SyncError.serverError(statusCode: 500, body: "fail")

        await vm.performLoad()

        XCTAssertNotNil(vm.errorMessage)
    }

    // MARK: - Filtering

    func testFilterBySearchText() async {
        let txs = [
            makeTx(id: "1", date: "2025-06-15", description: "NETTO Store"),
            makeTx(id: "2", date: "2025-06-14", description: "Amazon Prime"),
        ]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        vm.selectedMonth = "2025-06"

        await vm.performLoad()

        vm.searchText = "NETTO"
        let filtered = vm.computeFilteredTransactions()
        XCTAssertEqual(filtered.count, 1)
        XCTAssertEqual(filtered[0].id, "1")
    }

    func testFilterSearchIsCaseInsensitive() async {
        let txs = [makeTx(id: "1", date: "2025-06-15", description: "NETTO Store")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        vm.selectedMonth = "2025-06"

        await vm.performLoad()

        vm.searchText = "netto"
        let filtered = vm.computeFilteredTransactions()
        XCTAssertEqual(filtered.count, 1)
    }

    func testFilterByCategory() async {
        let txs = [
            makeTx(id: "1", date: "2025-06-15", category: "Groceries"),
            makeTx(id: "2", date: "2025-06-14", category: "Transport"),
        ]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        vm.selectedMonth = "2025-06"

        await vm.performLoad()

        vm.searchText = "Transport"
        let filtered = vm.computeFilteredTransactions()
        XCTAssertEqual(filtered.count, 1)
        XCTAssertEqual(filtered[0].id, "2")
    }

    func testFilterUnclearedOnly() async {
        let txs = [
            makeTx(id: "1", date: "2025-06-15", cleared: false),
            makeTx(id: "2", date: "2025-06-14", cleared: true),
        ]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        vm.selectedMonth = "2025-06"

        await vm.performLoad()

        vm.showOnlyUncleared = true
        let filtered = vm.computeFilteredTransactions()
        XCTAssertEqual(filtered.count, 1)
        XCTAssertEqual(filtered[0].id, "1")
    }

    // MARK: - Grouping

    func testGroupedByDay() async {
        let txs = [
            makeTx(id: "1", date: "2025-06-15"),
            makeTx(id: "2", date: "2025-06-15"),
            makeTx(id: "3", date: "2025-06-14"),
        ]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        vm.selectedMonth = "2025-06"

        await vm.performLoad()

        let filtered = vm.computeFilteredTransactions()
        let grouped = vm.computeGrouped(filtered)
        XCTAssertEqual(grouped.count, 2)
        // Sorted by date descending
        XCTAssertEqual(grouped[0].day, "2025-06-15")
        XCTAssertEqual(grouped[0].items.count, 2)
        XCTAssertEqual(grouped[1].day, "2025-06-14")
        XCTAssertEqual(grouped[1].items.count, 1)
    }

    // MARK: - Transaction mutations

    func testCategorizeTransactionCallsServiceAndReloads() async {
        mock.budgetViewData = makeBudgetViewData()

        vm.categorizeTransaction(transactionId: "tx1", category: "Food")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertEqual(mock.categorizedTransactions.count, 1)
        XCTAssertEqual(mock.categorizedTransactions[0].id, "tx1")
        XCTAssertEqual(mock.categorizedTransactions[0].category, "Food")
        XCTAssertTrue(mock.fetchedMonths.count >= 1)
    }

    func testCategorizeEmptyCategoryIsRejected() async {
        vm.categorizeTransaction(transactionId: "tx1", category: "  ")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertTrue(mock.categorizedTransactions.isEmpty)
    }

    func testCategorizeErrorSetsMutationError() async {
        mock.updateCategoryError = SyncError.serverError(statusCode: 500, body: "fail")

        vm.categorizeTransaction(transactionId: "tx1", category: "Food")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertNotNil(vm.mutationError)
        XCTAssertNil(vm.errorMessage, "Mutation errors should not replace page content")
    }

    func testSetClearedErrorSetsMutationError() async {
        mock.updateClearedError = SyncError.serverError(statusCode: 500, body: "fail")

        vm.setTransactionCleared(transactionId: "tx1", cleared: true)
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertNotNil(vm.mutationError)
        XCTAssertNil(vm.errorMessage)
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
}
