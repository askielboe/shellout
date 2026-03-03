import Foundation
import Combine
import ShelloutCore

/// Configuration for connecting to the shellout-server.
struct SyncConfig {
    let serverURL: String
    let apiKey: String
}

/// Manages HTTP-based sync with the shellout-server.
///
/// Replaces the previous iCloud Drive filesystem sync. Pulls changesets from
/// the server on a timer and pushes local changesets after each write.
final class SyncService: ObservableObject {
    @Published var lastSyncDate: Date?
    @Published var isInitialized: Bool = false
    @Published var syncError: String?

    private static let deviceIdKey = "shellout_device_id"

    private(set) var deviceId: String?
    private let config: SyncConfig
    private var timer: Timer?
    private var dbPath: String?

    /// Creates a SyncService that syncs via HTTP to the shellout-server.
    init(config: SyncConfig) {
        self.config = config
    }

    /// Sets up the local database. If no local DB exists, downloads the baseline from the server.
    /// Uses a per-install device ID stored in UserDefaults so identity survives DB resets.
    /// Returns nil on success, or an error message on failure.
    func setup() async -> String? {
        let localURL = shelloutLocalDBURL()
        let path = localURL.path

        if !FileManager.default.fileExists(atPath: path) {
            if let error = await downloadBaseline() {
                return error
            }
        }

        dbPath = path

        // Per-install device ID: UserDefaults is the source of truth.
        // This survives baseline re-downloads (DB resets) but not app
        // uninstalls, which is the correct lifecycle for a device identity.
        do {
            if let stored = UserDefaults.standard.string(forKey: Self.deviceIdKey) {
                // UserDefaults has the ID — write it into the DB so the
                // Rust layer and server see a consistent identity.
                try saveDeviceId(dbPath: path, deviceId: stored)
                deviceId = stored
            } else {
                // First launch (or after uninstall): load/create from DB,
                // then persist to UserDefaults for future resilience.
                let id = try loadDeviceId(dbPath: path)
                UserDefaults.standard.set(id, forKey: Self.deviceIdKey)
                deviceId = id
            }
        } catch {
            return "Failed to load device ID: \(error.localizedDescription)"
        }

        await MainActor.run {
            isInitialized = true
        }
        return nil
    }

    /// Starts periodic polling for new changesets from the server.
    func start(interval: TimeInterval = 30.0) {
        timer?.invalidate()
        // Immediate first pull
        Task {
            await pull()
        }
        // Schedule recurring pulls on the main run loop
        DispatchQueue.main.async { [weak self] in
            self?.timer = Timer.scheduledTimer(withTimeInterval: interval, repeats: true) { [weak self] _ in
                Task { [weak self] in
                    await self?.pull()
                }
            }
        }
    }

    /// Stops polling.
    func stop() {
        timer?.invalidate()
        timer = nil
    }

    /// Pushes a local changeset to the server.
    ///
    /// Loads the next sequence number, sends the changeset, and increments the sequence.
    func push(changeset: Data) async throws {
        guard let dbPath else {
            throw SyncError.notInitialized
        }

        let seq = try loadNextSeqFfi(dbPath: dbPath)
        guard let deviceId else {
            throw SyncError.notInitialized
        }

        let base64 = changeset.base64EncodedString()
        let body: [String: Any] = [
            "device_id": deviceId,
            "seq": seq,
            "changeset": base64,
        ]

        let url = try buildURL(path: "/api/v1/sync/push")
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")
        request.httpBody = try JSONSerialization.data(withJSONObject: body)

        let (data, response) = try await URLSession.shared.data(for: request)

        guard let httpResponse = response as? HTTPURLResponse else {
            throw SyncError.invalidResponse
        }

        switch httpResponse.statusCode {
        case 200:
            // Normal success — advance sequence.
            break
        case 409:
            // Conflict means the server already applied this changeset
            // (e.g. a retry after an ambiguous network failure). Treat
            // it as success and advance the local sequence so we don't
            // get stuck retrying the same push.
            break
        default:
            let bodyStr = String(data: data, encoding: .utf8) ?? ""
            throw SyncError.serverError(statusCode: httpResponse.statusCode, body: bodyStr)
        }

        // Increment local sequence after successful push
        try saveNextSeqFfi(dbPath: dbPath, seq: seq + 1)
    }

    /// Pulls new changesets from the server and applies them locally.
    /// Returns true if any changesets were applied.
    @discardableResult
    func pull() async -> Bool {
        guard let dbPath else { return false }

        do {
            let since = try loadServerSeq(dbPath: dbPath)
            guard let deviceId else { return false }

            let url = try buildURL(path: "/api/v1/sync/pull", query: [
                URLQueryItem(name: "since", value: "\(since)"),
                URLQueryItem(name: "device_id", value: deviceId),
            ])
            var request = URLRequest(url: url)
            request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")

            let (data, response) = try await URLSession.shared.data(for: request)

            guard let httpResponse = response as? HTTPURLResponse, httpResponse.statusCode == 200 else {
                let statusCode = (response as? HTTPURLResponse)?.statusCode ?? 0
                let bodyStr = String(data: data, encoding: .utf8) ?? ""
                await setSyncError("Pull failed: HTTP \(statusCode) \(bodyStr)")
                return false
            }

            let pullResponse = try JSONDecoder().decode(PullResponse.self, from: data)

            guard !pullResponse.changesets.isEmpty else {
                await clearSyncError()
                return false
            }

            var lastAppliedSeq = since
            for cs in pullResponse.changesets {
                guard let bytes = Data(base64Encoded: cs.changeset) else { continue }
                do {
                    try applyChangesetToDb(dbPath: dbPath, changeset: bytes)
                    lastAppliedSeq = cs.seq
                } catch {
                    await setSyncError("Failed to apply changeset seq \(cs.seq): \(error.localizedDescription)")
                    // Save progress up to the last successfully applied changeset
                    if lastAppliedSeq > since {
                        try saveServerSeq(dbPath: dbPath, seq: lastAppliedSeq)
                    }
                    return lastAppliedSeq > since
                }
            }

            try saveServerSeq(dbPath: dbPath, seq: pullResponse.latestSeq)

            await MainActor.run { [weak self] in
                self?.lastSyncDate = Date()
                self?.syncError = nil
            }
            return true

        } catch {
            await setSyncError("Pull error: \(error.localizedDescription)")
            return false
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

    /// Downloads the baseline database from the server.
    private func downloadBaseline() async -> String? {
        do {
            let url = try buildURL(path: "/api/v1/sync/baseline")
            var request = URLRequest(url: url)
            request.setValue("Bearer \(config.apiKey)", forHTTPHeaderField: "Authorization")

            let (data, response) = try await URLSession.shared.data(for: request)

            guard let httpResponse = response as? HTTPURLResponse, httpResponse.statusCode == 200 else {
                let statusCode = (response as? HTTPURLResponse)?.statusCode ?? 0
                return "Baseline download failed: HTTP \(statusCode)"
            }

            let localURL = shelloutLocalDBURL()
            try data.write(to: localURL)

            // No need to clear the inherited device identity here —
            // setup() will overwrite it with the per-install ID from
            // UserDefaults (or create a new one on first launch).

            // Store the server sequence from the response header
            if let seqStr = httpResponse.value(forHTTPHeaderField: "X-Latest-Seq"),
               let seq = Int64(seqStr) {
                try saveServerSeq(dbPath: localURL.path, seq: seq)
            }

            return nil
        } catch {
            return "Baseline download error: \(error.localizedDescription)"
        }
    }

    /// Builds a URL from the server config with an optional path and query items.
    private func buildURL(path: String, query: [URLQueryItem]? = nil) throws -> URL {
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

    private func setSyncError(_ message: String) async {
        await MainActor.run { [weak self] in
            self?.syncError = message
        }
    }

    private func clearSyncError() async {
        await MainActor.run { [weak self] in
            self?.syncError = nil
        }
    }
}

// MARK: - Response Types

struct PullResponse: Decodable {
    let changesets: [PullChangeset]
    let latestSeq: Int64

    enum CodingKeys: String, CodingKey {
        case changesets
        case latestSeq = "latest_seq"
    }
}

struct PullChangeset: Decodable {
    let seq: Int64
    let originDevice: String
    let changeset: String  // base64 encoded

    enum CodingKeys: String, CodingKey {
        case seq
        case originDevice = "origin_device"
        case changeset
    }
}

// MARK: - Errors

enum SyncError: LocalizedError {
    case notInitialized
    case invalidURL
    case invalidCategory
    case invalidResponse
    case serverError(statusCode: Int, body: String)

    var errorDescription: String? {
        switch self {
        case .notInitialized:
            return "Sync service not initialized"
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

// MARK: - Helpers

/// Returns the local persistent database URL in the app sandbox.
func shelloutLocalDBURL() -> URL {
    let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first!
    let dir = appSupport.appendingPathComponent("Shellout")
    try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    return dir.appendingPathComponent("transactions.db")
}
