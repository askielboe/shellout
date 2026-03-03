// swift-tools-version:5.10
import PackageDescription

let package = Package(
    name: "ShelloutBudget",
    platforms: [.iOS(.v17), .macOS(.v14)],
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
            ]
        ),
        .testTarget(
            name: "ShelloutBudgetTests",
            dependencies: ["ShelloutBudget"],
            path: "ShelloutBudgetTests"
        ),
    ]
)
