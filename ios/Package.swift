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
            ],
            sources: [
                "Models.swift",
                "Formatting.swift",
                "Helpers.swift",
            ]
        ),
        .testTarget(
            name: "ShelloutBudgetTests",
            dependencies: ["ShelloutBudget"],
            path: "ShelloutBudgetTests"
        ),
    ]
)
