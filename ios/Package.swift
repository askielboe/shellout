// swift-tools-version:6.0
import PackageDescription

let package = Package(
    name: "ShelloutBudget",
    platforms: [.iOS(.v18), .macOS(.v15)],
    targets: [
        .target(
            name: "ShelloutBudget",
            path: "ShelloutBudget",
            exclude: [
                "ShelloutBudget.entitlements",
                "ShelloutBudgetApp.swift",
                "ContentView.swift",
                "BudgetListView.swift",
                "TransactionsView.swift",
                "TransactionListComponents.swift",
                "SchedulesView.swift",
                "SyncedRootView.swift",
                "Assets.xcassets",
            ]
        ),
        .testTarget(
            name: "ShelloutBudgetTests",
            dependencies: ["ShelloutBudget"],
            path: "ShelloutBudgetTests"
        ),
    ]
)
