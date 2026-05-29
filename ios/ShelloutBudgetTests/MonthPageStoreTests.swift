import XCTest
@testable import ShelloutBudget

@MainActor
final class MonthPageStoreTests: XCTestCase {

    /// Records `loadData`/`cancelLoad` calls so tests can assert on the store's
    /// load and eviction behaviour.
    @MainActor
    final class SpyViewModel: MonthPageViewModel {
        let month: String
        var loadCount = 0
        var cancelCount = 0

        init(month: String) {
            self.month = month
        }

        func loadData() { loadCount += 1 }
        func cancelLoad() { cancelCount += 1 }
    }

    func testRefreshLoadsThreeMonthWindow() {
        let store = MonthPageStore<SpyViewModel>()
        var created: [String] = []
        store.refresh(around: "2025-06") { month in
            created.append(month)
            return SpyViewModel(month: month)
        }

        XCTAssertEqual(Set(created), ["2025-05", "2025-06", "2025-07"])
        XCTAssertNotNil(store.viewModel(for: "2025-05"))
        XCTAssertNotNil(store.viewModel(for: "2025-06"))
        XCTAssertNotNil(store.viewModel(for: "2025-07"))
        XCTAssertEqual(store.viewModel(for: "2025-06")?.loadCount, 1)
    }

    func testRefreshEvictsAndCancelsMonthsOutsideWindow() {
        let store = MonthPageStore<SpyViewModel>()
        var spies: [String: SpyViewModel] = [:]
        let make: (String) -> SpyViewModel = { month in
            let vm = SpyViewModel(month: month)
            spies[month] = vm
            return vm
        }

        store.refresh(around: "2025-06", make: make) // 05, 06, 07
        store.refresh(around: "2025-08", make: make) // 07, 08, 09

        XCTAssertNil(store.viewModel(for: "2025-05"))
        XCTAssertNil(store.viewModel(for: "2025-06"))
        XCTAssertEqual(spies["2025-05"]?.cancelCount, 1)
        XCTAssertEqual(spies["2025-06"]?.cancelCount, 1)

        // 2025-07 was in both windows: retained, not recreated, not cancelled.
        XCTAssertNotNil(store.viewModel(for: "2025-07"))
        XCTAssertEqual(spies["2025-07"]?.cancelCount, 0)
        XCTAssertEqual(spies["2025-07"]?.loadCount, 1)
    }

    func testRefreshReusesExistingViewModelForSameMonth() {
        let store = MonthPageStore<SpyViewModel>()
        var makeCount = 0
        let make: (String) -> SpyViewModel = { month in
            makeCount += 1
            return SpyViewModel(month: month)
        }

        store.refresh(around: "2025-06", make: make)
        let vm = store.viewModel(for: "2025-06")
        store.refresh(around: "2025-06", make: make)

        XCTAssertEqual(makeCount, 3)
        XCTAssertTrue(store.viewModel(for: "2025-06") === vm)
        XCTAssertEqual(vm?.loadCount, 1)
    }

    func testViewModelForReturnsNilWhenNotLoaded() {
        let store = MonthPageStore<SpyViewModel>()
        XCTAssertNil(store.viewModel(for: "2025-06"))
    }

    func testCancelAllCancelsEveryViewModel() {
        let store = MonthPageStore<SpyViewModel>()
        var spies: [SpyViewModel] = []
        store.refresh(around: "2025-06") { month in
            let vm = SpyViewModel(month: month)
            spies.append(vm)
            return vm
        }

        store.cancelAll()

        XCTAssertEqual(spies.count, 3)
        for spy in spies {
            XCTAssertEqual(spy.cancelCount, 1)
        }
    }
}
