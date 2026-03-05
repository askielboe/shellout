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
///
/// Thread-safe: all stored properties are immutable after init.
final class SyncService: SyncServiceProtocol, @unchecked Sendable {
    private let config: SyncConfig
    private let session: URLSession

    /// Cached decoder for server JSON responses (snake_case keys, string Decimals).
    private static let decoder: JSONDecoder = {
        let d = JSONDecoder()
        return d
    }()

    /// Creates a SyncService that communicates via HTTP to the shellout-server.
    ///
    /// - Parameters:
    ///   - config: Server URL and API key.
    ///   - session: URLSession to use for requests (default: `.shared`). Pass a custom session for testing.
    init(config: SyncConfig, session: URLSession = .shared) {
        self.config = config
        self.session = session
    }

    /// Validates the connection by fetching the health endpoint.
    /// Returns nil on success, or an error message on failure.
    func validateConnection() async -> String? {
        do {
            let request = try buildRequest(method: "GET", path: "/health")
            let (_, response) = try await session.data(for: request)

            guard let httpResponse = response as? HTTPURLResponse, httpResponse.statusCode == 200 else {
                let statusCode = (response as? HTTPURLResponse)?.statusCode ?? 0
                return "Connection failed: HTTP \(statusCode)"
            }
            return nil
        } catch let error as URLError {
            return "Connection failed: \(SyncError.networkError(error).localizedDescription)"
        } catch {
            return "Connection failed: \(error.localizedDescription)"
        }
    }

    /// Fetches budget view data for a given month from the server.
    func fetchBudgetViewData(month: String) async throws -> BudgetViewData {
        let request = try buildRequest(method: "GET", path: "/api/v1/budget-view/\(month)")
        let data = try await performRequest(request)
        return try Self.decoder.decode(BudgetViewData.self, from: data)
    }

    /// Saves a budget amount for a category and month on the server.
    func saveBudget(category: String, month: String, amount: Decimal) async throws {
        let request = try buildRequest(
            method: "PUT",
            path: "/api/v1/budgets/\(encodePathSegment(category))/\(month)",
            body: ["amount": "\(amount)"]
        )
        _ = try await performRequest(request)
    }

    /// Deletes a budget for a category and month on the server.
    func deleteBudget(category: String, month: String) async throws {
        let request = try buildRequest(
            method: "DELETE",
            path: "/api/v1/budgets/\(encodePathSegment(category))/\(month)"
        )
        _ = try await performRequest(request)
    }

    /// Updates the user category for a transaction on the server.
    ///
    /// The server also marks the transaction as cleared.
    func updateTransactionCategory(transactionId: String, category: String) async throws {
        let trimmedCategory = category.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedCategory.isEmpty else {
            throw SyncError.invalidCategory
        }

        let request = try buildRequest(
            method: "PATCH",
            path: "/api/v1/transactions/\(encodePathSegment(transactionId))/category",
            body: ["category": trimmedCategory]
        )
        _ = try await performRequest(request)
    }

    /// Updates cleared status for a transaction on the server.
    func updateTransactionCleared(transactionId: String, cleared: Bool) async throws {
        let request = try buildRequest(
            method: "PATCH",
            path: "/api/v1/transactions/\(encodePathSegment(transactionId))/cleared",
            body: ["cleared": cleared]
        )
        _ = try await performRequest(request)
    }

    /// Updates next-month flag for a transaction on the server.
    func updateTransactionNextMonth(transactionId: String, nextMonth: Bool) async throws {
        let request = try buildRequest(
            method: "PATCH",
            path: "/api/v1/transactions/\(encodePathSegment(transactionId))/next-month",
            body: ["next_month": nextMonth]
        )
        _ = try await performRequest(request)
    }

    /// Updates notes for a transaction on the server.
    func updateTransactionNotes(transactionId: String, notes: String?) async throws {
        let body: [String: Any] = ["notes": notes as Any]
        let request = try buildRequest(
            method: "PATCH",
            path: "/api/v1/transactions/\(encodePathSegment(transactionId))/notes",
            body: body
        )
        _ = try await performRequest(request)
    }

    // MARK: - Schedules

    /// Fetches all scheduled transactions from the server.
    func fetchSchedules() async throws -> [ScheduledTransaction] {
        let request = try buildRequest(method: "GET", path: "/api/v1/schedules")
        let data = try await performRequest(request)
        return try Self.decoder.decode([ScheduledTransaction].self, from: data)
    }

    /// Creates a new scheduled transaction on the server.
    func createSchedule(_ schedule: ScheduledTransaction) async throws {
        let request = try buildCodableRequest(method: "POST", path: "/api/v1/schedules", body: schedule)
        _ = try await performRequest(request)
    }

    /// Updates an existing scheduled transaction on the server.
    func updateSchedule(_ schedule: ScheduledTransaction) async throws {
        let request = try buildCodableRequest(
            method: "PUT",
            path: "/api/v1/schedules/\(encodePathSegment(schedule.id))",
            body: schedule
        )
        _ = try await performRequest(request)
    }

    /// Deletes a scheduled transaction by ID.
    func deleteSchedule(id: String) async throws {
        let request = try buildRequest(
            method: "DELETE",
            path: "/api/v1/schedules/\(encodePathSegment(id))"
        )
        _ = try await performRequest(request)
    }

    /// Records a match between a schedule and a transaction.
    func matchTransaction(scheduleId: String, transactionId: String) async throws {
        let request = try buildRequest(
            method: "POST",
            path: "/api/v1/schedules/\(encodePathSegment(scheduleId))/match/\(encodePathSegment(transactionId))"
        )
        _ = try await performRequest(request)
    }

    /// Fetches recurring suggestions (active and ignored).
    func fetchSuggestions() async throws -> SuggestionsResponse {
        let request = try buildRequest(method: "GET", path: "/api/v1/schedules/suggestions")
        let data = try await performRequest(request)
        return try Self.decoder.decode(SuggestionsResponse.self, from: data)
    }

    /// Ignores a recurring suggestion by ID.
    func ignoreSuggestion(id: String) async throws {
        let request = try buildRequest(
            method: "POST",
            path: "/api/v1/schedules/suggestions/\(encodePathSegment(id))/ignore"
        )
        _ = try await performRequest(request)
    }

    /// Fetches the set of transaction IDs already matched to schedules.
    func fetchMatchedTransactionIds() async throws -> Set<String> {
        let request = try buildRequest(method: "GET", path: "/api/v1/schedules/matched")
        let data = try await performRequest(request)
        return try Self.decoder.decode(Set<String>.self, from: data)
    }

    // MARK: - Private: Request Building

    /// Builds an authenticated URLRequest with optional JSON body.
    private nonisolated func buildRequest(
        method: String,
        path: String,
        body: [String: Any]? = nil
    ) throws -> URLRequest {
        let url = try buildURL(path: path)
        var request = URLRequest(url: url)
        request.httpMethod = method
        request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")

        if let body {
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONSerialization.data(withJSONObject: body)
        }

        return request
    }

    /// Builds an authenticated URLRequest with a Codable body.
    private nonisolated func buildCodableRequest<T: Encodable>(
        method: String,
        path: String,
        body: T
    ) throws -> URLRequest {
        let url = try buildURL(path: path)
        var request = URLRequest(url: url)
        request.httpMethod = method
        request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(body)
        return request
    }

    /// Executes a request and validates the HTTP response.
    ///
    /// - Returns: The response body data on success.
    /// - Throws: `SyncError` for HTTP errors, or wraps network errors in `SyncError.networkError`.
    private func performRequest(_ request: URLRequest) async throws -> Data {
        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await session.data(for: request)
        } catch let urlError as URLError {
            throw SyncError.networkError(urlError)
        }

        guard let httpResponse = response as? HTTPURLResponse else {
            throw SyncError.invalidResponse
        }
        guard httpResponse.statusCode == 200 else {
            let bodyStr = String(data: data, encoding: .utf8) ?? ""
            throw SyncError.serverError(statusCode: httpResponse.statusCode, body: bodyStr)
        }
        return data
    }

    // MARK: - Private: URL Building

    /// Character set for encoding a single URL path segment.
    ///
    /// Unlike `.urlPathAllowed`, this set does NOT include `/`, ensuring that
    /// values containing slashes are properly percent-encoded rather than
    /// creating extra path segments (which would cause 404s).
    nonisolated private static let pathSegmentAllowed: CharacterSet = {
        var cs = CharacterSet.urlPathAllowed
        cs.remove(charactersIn: "/")
        return cs
    }()

    /// Percent-encodes a value for use as a single URL path segment.
    private nonisolated func encodePathSegment(_ value: String) -> String {
        value.addingPercentEncoding(withAllowedCharacters: Self.pathSegmentAllowed) ?? value
    }

    /// Builds a URL from the server config with an optional path and query items.
    private nonisolated func buildURL(path: String, query: [URLQueryItem]? = nil) throws -> URL {
        var base = config.serverURL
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

/// Errors from server communication.
///
/// Provides user-friendly descriptions for display in alerts.
enum SyncError: LocalizedError {
    case invalidURL
    case invalidCategory
    case invalidResponse
    case serverError(statusCode: Int, body: String)
    case networkError(URLError)

    var errorDescription: String? {
        switch self {
        case .invalidURL:
            return "Invalid server URL"
        case .invalidCategory:
            return "Category cannot be empty"
        case .invalidResponse:
            return "Invalid response from server"
        case .serverError(let statusCode, let body):
            if statusCode == 401 {
                return "Authentication failed. Check your API key."
            }
            if statusCode == 404 {
                return "Resource not found on server"
            }
            if statusCode >= 500 {
                return "Server error (\(statusCode)). Please try again."
            }
            let preview = body.prefix(100)
            return "Server error \(statusCode): \(preview)"
        case .networkError(let urlError):
            return Self.userFriendlyMessage(for: urlError)
        }
    }

    /// Returns a user-friendly message for common URLError codes.
    private static func userFriendlyMessage(for error: URLError) -> String {
        switch error.code {
        case .notConnectedToInternet:
            return "No internet connection"
        case .timedOut:
            return "Request timed out"
        case .cannotFindHost, .cannotConnectToHost:
            return "Cannot reach server"
        case .secureConnectionFailed:
            return "Secure connection failed"
        case .networkConnectionLost:
            return "Connection lost"
        default:
            return error.localizedDescription
        }
    }
}
