import SwiftUI

/// Root tab view shown after the app has connected to the server.
struct SyncedRootView: View {
    @ObservedObject var syncService: SyncService
    let onReset: () -> Void

    var body: some View {
        TabView {
            BudgetListView(
                syncService: syncService,
                onReset: onReset
            )
            .tabItem {
                Label("Budget", systemImage: "chart.bar.doc.horizontal")
            }

            TransactionsView(
                syncService: syncService,
                onReset: onReset
            )
            .tabItem {
                Label("Transactions", systemImage: "list.bullet.rectangle")
            }
        }
    }
}
