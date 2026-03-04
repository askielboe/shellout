import Foundation

/// Configuration for connecting to the shellout-server.
struct SyncConfig: Sendable {
    let serverURL: String
    let apiKey: String
}

/// HTTP-only client for the shellout-server.
///
/// All data access and mutations go through the server's REST API.
/// No local database or Rust FFI required.
@MainActor
@Observable
final class SyncService {
    var syncError: String?

    private let config: SyncConfig

    /// Creates a SyncService that communicates via HTTP to the shellout-server.
    init(config: SyncConfig) {
        self.config = config
    }

    /// Validates the connection by fetching the health endpoint.
    /// Returns nil on success, or an error message on failure.
    func validateConnection() async -> String? {
        do {
            let url = try buildURL(path: "/api/v1/health")
            var request = URLRequest(url: url)
            request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")

            let (_, response) = try await URLSession.shared.data(for: request)

            guard let httpResponse = response as? HTTPURLResponse, httpResponse.statusCode == 200 else {
                let statusCode = (response as? HTTPURLResponse)?.statusCode ?? 0
                return "Connection failed: HTTP \(statusCode)"
            }
            return nil
        } catch {
            return "Connection failed: \(error.localizedDescription)"
        }
    }

    /// Fetches budget view data for a given month from the server.
    func fetchBudgetViewData(month: String) async throws -> BudgetViewData {
        let url = try buildURL(path: "/api/v1/budget-view/\(month)")
        var request = URLRequest(url: url)
        request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")

        let (data, response) = try await URLSession.shared.data(for: request)
        guard let httpResponse = response as? HTTPURLResponse else {
            throw SyncError.invalidResponse
        }
        guard httpResponse.statusCode == 200 else {
            let bodyStr = String(data: data, encoding: .utf8) ?? ""
            throw SyncError.serverError(statusCode: httpResponse.statusCode, body: bodyStr)
        }

        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(BudgetViewData.self, from: data)
    }

    /// Saves a budget amount for a category and month on the server.
    func saveBudget(category: String, month: String, amount: Decimal) async throws {
        let encodedCategory = category.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? category
        let url = try buildURL(path: "/api/v1/budgets/\(encodedCategory)/\(month)")
        var request = URLRequest(url: url)
        request.httpMethod = "PUT"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")
        request.httpBody = try JSONSerialization.data(withJSONObject: [
            "amount": "\(amount)",
        ])

        let (data, response) = try await URLSession.shared.data(for: request)
        guard let httpResponse = response as? HTTPURLResponse else {
            throw SyncError.invalidResponse
        }
        guard httpResponse.statusCode == 200 else {
            let bodyStr = String(data: data, encoding: .utf8) ?? ""
            throw SyncError.serverError(statusCode: httpResponse.statusCode, body: bodyStr)
        }
    }

    /// Deletes a budget for a category and month on the server.
    func deleteBudget(category: String, month: String) async throws {
        let encodedCategory = category.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? category
        let url = try buildURL(path: "/api/v1/budgets/\(encodedCategory)/\(month)")
        var request = URLRequest(url: url)
        request.httpMethod = "DELETE"
        request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")

        let (data, response) = try await URLSession.shared.data(for: request)
        guard let httpResponse = response as? HTTPURLResponse else {
            throw SyncError.invalidResponse
        }
        guard httpResponse.statusCode == 200 else {
            let bodyStr = String(data: data, encoding: .utf8) ?? ""
            throw SyncError.serverError(statusCode: httpResponse.statusCode, body: bodyStr)
        }
    }

    /// Updates the user category for a transaction on the server.
    ///
    /// The server also marks the transaction as cleared.
    func updateTransactionCategory(transactionId: String, category: String) async throws {
        let trimmedCategory = category.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedCategory.isEmpty else {
            throw SyncError.invalidCategory
        }

        let encodedTransactionId = transactionId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? transactionId
        let url = try buildURL(path: "/api/v1/transactions/\(encodedTransactionId)/category")
        var request = URLRequest(url: url)
        request.httpMethod = "PATCH"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")
        request.httpBody = try JSONSerialization.data(withJSONObject: [
            "category": trimmedCategory,
        ])

        let (data, response) = try await URLSession.shared.data(for: request)
        guard let httpResponse = response as? HTTPURLResponse else {
            throw SyncError.invalidResponse
        }
        guard httpResponse.statusCode == 200 else {
            let bodyStr = String(data: data, encoding: .utf8) ?? ""
            throw SyncError.serverError(statusCode: httpResponse.statusCode, body: bodyStr)
        }
    }

    /// Updates cleared status for a transaction on the server.
    func updateTransactionCleared(transactionId: String, cleared: Bool) async throws {
        let encodedTransactionId = transactionId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? transactionId
        let url = try buildURL(path: "/api/v1/transactions/\(encodedTransactionId)/cleared")
        var request = URLRequest(url: url)
        request.httpMethod = "PATCH"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")
        request.httpBody = try JSONSerialization.data(withJSONObject: [
            "cleared": cleared,
        ])

        let (data, response) = try await URLSession.shared.data(for: request)
        guard let httpResponse = response as? HTTPURLResponse else {
            throw SyncError.invalidResponse
        }
        guard httpResponse.statusCode == 200 else {
            let bodyStr = String(data: data, encoding: .utf8) ?? ""
            throw SyncError.serverError(statusCode: httpResponse.statusCode, body: bodyStr)
        }
    }

    // MARK: - Private

    /// Builds a URL from the server config with an optional path and query items.
    private nonisolated func buildURL(path: String, query: [URLQueryItem]? = nil) throws -> URL {
        var base = config.serverURL
        // Ensure no trailing slash
        while base.hasSuffix("/") { base = String(base.dropLast()) }

        guard var components = URLComponents(string: base + path) else {
            throw SyncError.invalidURL
        }
        if let query, !query.isEmpty {
            components.queryItems = query
        }
        guard let url = components.url else {
            throw SyncError.invalidURL
        }
        return url
    }
}

// MARK: - Errors

enum SyncError: LocalizedError {
    case invalidURL
    case invalidCategory
    case invalidResponse
    case serverError(statusCode: Int, body: String)

    var errorDescription: String? {
        switch self {
        case .invalidURL:
            return "Invalid server URL"
        case .invalidCategory:
            return "Category cannot be empty"
        case .invalidResponse:
            return "Invalid response from server"
        case .serverError(let statusCode, let body):
            return "Server error \(statusCode): \(body)"
        }
    }
}
