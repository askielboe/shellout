import Foundation

/// A view model that backs a single month page and can load or cancel its data.
@MainActor
protocol MonthPageViewModel: AnyObject {
    func loadData()
    func cancelLoad()
}

/// Caches per-month view models in a sliding 3-month window for paged navigation.
///
/// Holds at most the previous, current, and next month's view models. Call
/// `refresh(around:make:)` whenever the visible month changes to preload the
/// adjacent months and evict (and cancel) any view models outside the window.
@MainActor
@Observable
final class MonthPageStore<VM: MonthPageViewModel> {
    private(set) var viewModels: [String: VM] = [:]

    /// Returns the cached view model for `month`, if loaded.
    func viewModel(for month: String) -> VM? {
        viewModels[month]
    }

    /// Ensures the 3-month window around `month` is loaded — creating missing
    /// view models with `make` and loading them — then evicts and cancels any
    /// view models that fall outside the window.
    func refresh(around month: String, make: (String) -> VM) {
        let window = monthWindow(month)
        for m in window where viewModels[m] == nil {
            let vm = make(m)
            viewModels[m] = vm
            vm.loadData()
        }
        let active = Set(window)
        for key in viewModels.keys where !active.contains(key) {
            viewModels[key]?.cancelLoad()
            viewModels.removeValue(forKey: key)
        }
    }

    /// Cancels in-flight loads for every cached view model.
    func cancelAll() {
        for vm in viewModels.values {
            vm.cancelLoad()
        }
    }
}
