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
        nextMonth: Bool = false,
        notes: String? = nil
    ) -> Transaction {
        Transaction(
            id: id, accountName: account, date: date,
            description: description, categoryName: category,
            userCategory: userCategory, amount: amount,
            balance: 100, currency: currency,
            cleared: cleared, nextMonth: nextMonth,
            notes: notes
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

    // MARK: - Transaction mutations (optimistic)

    func testCategorizeTransactionOptimisticallyUpdates() async {
        let txs = [makeTx(id: "tx1", category: "Uncategorized")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.categorizeTransaction(transactionId: "tx1", category: "Food")

        // Optimistic: local state updated immediately
        XCTAssertEqual(vm.transactions.first(where: { $0.id == "tx1" })?.userCategory, "Food")
        XCTAssertTrue(vm.transactions.first(where: { $0.id == "tx1" })?.cleared ?? false)
    }

    func testCategorizeTransactionCallsServiceAndReloads() async {
        let txs = [makeTx(id: "tx1", category: "Uncategorized")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.categorizeTransaction(transactionId: "tx1", category: "Food")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertEqual(mock.categorizedTransactions.count, 1)
        XCTAssertEqual(mock.categorizedTransactions[0].id, "tx1")
        XCTAssertEqual(mock.categorizedTransactions[0].category, "Food")
        XCTAssertTrue(mock.fetchedMonths.count >= 1)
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

    func testCategorizeEmptyCategoryIsRejected() async {
        vm.categorizeTransaction(transactionId: "tx1", category: "  ")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertTrue(mock.categorizedTransactions.isEmpty)
    }

    func testCategorizeErrorSetsMutationError() async {
        let txs = [makeTx(id: "tx1", category: "Uncategorized")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()
        mock.updateCategoryError = SyncError.serverError(statusCode: 500, body: "fail")

        vm.categorizeTransaction(transactionId: "tx1", category: "Food")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertNotNil(vm.mutationError)
        XCTAssertNil(vm.errorMessage, "Mutation errors should not replace page content")
    }

    func testSetClearedOptimisticallyUpdates() async {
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

    func testSelectAll() async {
        let txs = [makeTx(id: "1", date: "2025-06-15"), makeTx(id: "2", date: "2025-06-14")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        vm.selectedMonth = "2025-06"
        await vm.performLoad()

        let filtered = vm.computeFilteredTransactions()
        vm.selectAll(from: filtered)

        XCTAssertEqual(vm.selectedTransactionIds.count, 2)
    }

    func testBulkSetClearedOptimisticallyUpdates() async {
        let txs = [makeTx(id: "tx1", cleared: false), makeTx(id: "tx2", cleared: false)]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.isSelectMode = true
        vm.selectedTransactionIds = ["tx1", "tx2"]
        vm.bulkSetCleared(cleared: true)

        // Optimistic: both updated immediately
        XCTAssertTrue(vm.transactions.first(where: { $0.id == "tx1" })?.cleared ?? false)
        XCTAssertTrue(vm.transactions.first(where: { $0.id == "tx2" })?.cleared ?? false)
        // Select mode exited
        XCTAssertFalse(vm.isSelectMode)
        XCTAssertTrue(vm.selectedTransactionIds.isEmpty)
    }

    func testBulkCategorizeOptimisticallyUpdates() async {
        let txs = [makeTx(id: "tx1", category: "A"), makeTx(id: "tx2", category: "B")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.isSelectMode = true
        vm.selectedTransactionIds = ["tx1", "tx2"]
        vm.bulkCategorize(category: "Food")

        XCTAssertEqual(vm.transactions.first(where: { $0.id == "tx1" })?.userCategory, "Food")
        XCTAssertEqual(vm.transactions.first(where: { $0.id == "tx2" })?.userCategory, "Food")
        XCTAssertFalse(vm.isSelectMode)
    }

    // MARK: - Account filter

    func testAvailableAccountsReturnsSortedUniqueNames() async {
        let txs = [
            makeTx(id: "1", account: "Savings"),
            makeTx(id: "2", account: "Checking"),
            makeTx(id: "3", account: "Savings"),  // duplicate
            makeTx(id: "4", account: "Business"),
        ]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        XCTAssertEqual(vm.availableAccounts, ["Business", "Checking", "Savings"])
    }

    func testFilterBySelectedAccount() async {
        let txs = [
            makeTx(id: "1", date: "2025-06-15", account: "Checking"),
            makeTx(id: "2", date: "2025-06-14", account: "Savings"),
            makeTx(id: "3", date: "2025-06-13", account: "Checking"),
        ]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        vm.selectedMonth = "2025-06"
        await vm.performLoad()

        vm.selectedAccount = "Checking"
        let filtered = vm.computeFilteredTransactions()
        XCTAssertEqual(filtered.count, 2)
        XCTAssertTrue(filtered.allSatisfy { $0.accountName == "Checking" })
    }

    func testFilterByAccountNilShowsAll() async {
        let txs = [
            makeTx(id: "1", date: "2025-06-15", account: "Checking"),
            makeTx(id: "2", date: "2025-06-14", account: "Savings"),
        ]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        vm.selectedMonth = "2025-06"
        await vm.performLoad()

        vm.selectedAccount = nil
        let filtered = vm.computeFilteredTransactions()
        XCTAssertEqual(filtered.count, 2)
    }

    func testFilterByAccountCombinesWithSearchText() async {
        let txs = [
            makeTx(id: "1", date: "2025-06-15", description: "NETTO", account: "Checking"),
            makeTx(id: "2", date: "2025-06-14", description: "NETTO", account: "Savings"),
            makeTx(id: "3", date: "2025-06-13", description: "Amazon", account: "Checking"),
        ]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        vm.selectedMonth = "2025-06"
        await vm.performLoad()

        vm.selectedAccount = "Checking"
        vm.searchText = "NETTO"
        let filtered = vm.computeFilteredTransactions()
        XCTAssertEqual(filtered.count, 1)
        XCTAssertEqual(filtered[0].id, "1")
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

    // MARK: - Notes mutations

    func testSetNotesOptimisticallyUpdates() async {
        let txs = [makeTx(id: "tx1", notes: nil)]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.setTransactionNotes(transactionId: "tx1", notes: "Hello")

        XCTAssertEqual(vm.transactions.first(where: { $0.id == "tx1" })?.notes, "Hello")
    }

    func testSetNotesRevertsOnError() async {
        let txs = [makeTx(id: "tx1", notes: "Original")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()
        mock.updateNotesError = SyncError.serverError(statusCode: 500, body: "fail")

        vm.setTransactionNotes(transactionId: "tx1", notes: "New")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertEqual(vm.transactions.first(where: { $0.id == "tx1" })?.notes, "Original")
        XCTAssertNotNil(vm.mutationError)
        XCTAssertNil(vm.errorMessage)
    }

    func testSetNotesClearsNote() async {
        let txs = [makeTx(id: "tx1", notes: "Existing")]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.setTransactionNotes(transactionId: "tx1", notes: nil)

        XCTAssertNil(vm.transactions.first(where: { $0.id == "tx1" })?.notes)
    }

    func testSetNotesCallsService() async {
        let txs = [makeTx(id: "tx1", notes: nil)]
        mock.budgetViewData = makeBudgetViewData(transactions: txs)
        await vm.performLoad()

        vm.setTransactionNotes(transactionId: "tx1", notes: "Test note")
        try? await Task.sleep(for: .milliseconds(50))

        XCTAssertEqual(mock.notesTransactions.count, 1)
        XCTAssertEqual(mock.notesTransactions[0].id, "tx1")
        XCTAssertEqual(mock.notesTransactions[0].notes, "Test note")
    }
}
