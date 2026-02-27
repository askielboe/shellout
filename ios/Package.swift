// swift-tools-version:5.10
import PackageDescription

let package = Package(
    name: "ShelloutBudget",
    platforms: [.iOS(.v17), .macOS(.v14)],
    targets: [
        .target(
            name: "CSQLite",
            path: "ShelloutBudget/SQLite",
            publicHeadersPath: ".",
            cSettings: [
                .define("SQLITE_ENABLE_SESSION"),
                .define("SQLITE_ENABLE_PREUPDATE_HOOK"),
                .define("SQLITE_ENABLE_FTS5"),
            ]
        ),
        .target(
            name: "ShelloutBudget",
            dependencies: ["CSQLite"],
            path: "ShelloutBudget",
            exclude: [
                "ShelloutBudget.entitlements",
                "ShelloutBudgetApp.swift",
                "ContentView.swift",
                "BudgetListView.swift",
                "SQLite",
            ],
            sources: [
                "Models.swift",
                "BudgetCalculator.swift",
                "DatabaseReader.swift",
                "SyncService.swift",
            ]
        ),
        .testTarget(
            name: "ShelloutBudgetTests",
            dependencies: ["ShelloutBudget"],
            path: "ShelloutBudgetTests"
        ),
    ]
)
