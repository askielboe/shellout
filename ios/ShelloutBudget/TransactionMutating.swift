import Foundation

/// Shared optimistic-mutation helpers for view models that edit a `transactions` array.
///
/// Conforming types apply a change to local state immediately, fire the server
/// mutation in the background, and revert on failure — the app's core
/// optimistic-UI contract. See `mutateTransaction` and `bulkMutate`.
@MainActor
protocol TransactionMutating: AnyObject {
    var transactions: [Transaction] { get set }
    var selectedTransactionIds: Set<String> { get set }
    var mutationError: String? { get set }
    func loadData()
    func exitSelectMode()
}

extension TransactionMutating {
    /// Optimistically transforms a single transaction, runs `perform` in the
    /// background, and reverts the local change (by id) if it throws.
    ///
    /// On success, triggers a background `loadData()` to pick up server-computed
    /// values. On failure, restores the original transaction and surfaces the
    /// error via `mutationError`.
    func mutateTransaction(
        id: String,
        transform: (Transaction) -> Transaction,
        perform: @escaping () async throws -> Void
    ) {
        guard let idx = transactions.firstIndex(where: { $0.id == id }) else { return }
        let original = transactions[idx]

        transactions[idx] = transform(original)

        Task {
            do {
                try await perform()
                loadData()
            } catch {
                if let revertIdx = transactions.firstIndex(where: { $0.id == id }) {
                    transactions[revertIdx] = original
                }
                mutationError = error.localizedDescription
            }
        }
    }

    /// Optimistically transforms every currently selected transaction, runs
    /// `perform` once per id, and reverts only the ones that fail.
    ///
    /// Exits select mode immediately. After all requests settle, any failures
    /// are reverted by id and `failureMessage` (given the failure count) is
    /// surfaced via `mutationError`. Always triggers a final `loadData()`.
    func bulkMutate(
        transform: (Transaction) -> Transaction,
        failureMessage: @escaping (Int) -> String,
        perform: @escaping (String) async throws -> Void
    ) {
        let ids = selectedTransactionIds
        var originals: [String: Transaction] = [:]
        for id in ids {
            guard let idx = transactions.firstIndex(where: { $0.id == id }) else { continue }
            originals[id] = transactions[idx]
            transactions[idx] = transform(transactions[idx])
        }

        exitSelectMode()

        Task {
            var failedIds: [String] = []
            for id in ids {
                do {
                    try await perform(id)
                } catch {
                    failedIds.append(id)
                }
            }
            if !failedIds.isEmpty {
                for id in failedIds {
                    if let original = originals[id],
                       let idx = transactions.firstIndex(where: { $0.id == id }) {
                        transactions[idx] = original
                    }
                }
                mutationError = failureMessage(failedIds.count)
            }
            loadData()
        }
    }
}
