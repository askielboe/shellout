import SwiftUI

/// Root tab view shown after the app has connected and initialized sync.
struct SyncedRootView: View {
    let databaseURL: URL
    @ObservedObject var syncService: SyncService
    let onReset: () -> Void

    var body: some View {
        TabView {
            BudgetListView(
                databaseURL: databaseURL,
                syncService: syncService,
                onReset: onReset
            )
            .tabItem {
                Label("Budget", systemImage: "chart.bar.doc.horizontal")
            }

            TransactionsView(
                databaseURL: databaseURL,
                syncService: syncService,
                onReset: onReset
            )
            .tabItem {
                Label("Transactions", systemImage: "list.bullet.rectangle")
            }
        }
    }
}
