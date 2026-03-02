import Foundation
import Combine
import SQLite3

/// Polls for and applies incoming changesets from iCloud Drive.
final class SyncService: ObservableObject {
    @Published var lastSyncDate: Date?
    @Published var isInitialized: Bool = false

    private let localDBURL: URL
    let icloudSyncDir: URL
    private(set) var deviceId: String?
    private var timer: Timer?
    private var peerTracking: [String: Int] = [:]

    /// Creates a SyncService that manages a local database copy synced via iCloud Drive.
    /// - Parameters:
    ///   - localDBURL: Path to the persistent local database in the app sandbox
    ///   - icloudSyncDir: Path to the iCloud Drive sync directory
    init(localDBURL: URL, icloudSyncDir: URL) {
        self.localDBURL = localDBURL
        self.icloudSyncDir = icloudSyncDir
    }

    /// Sets up the local database from the baseline if needed, then starts polling.
    /// Returns nil on success, or an error message on failure.
    func setup() -> String? {
        let fm = FileManager.default

        guard fm.fileExists(atPath: icloudSyncDir.path) else {
            return "iCloud sync directory not found at \(icloudSyncDir.path)"
        }

        let baselineURL = icloudSyncDir.appendingPathComponent("baseline.db")
        let copiedBaseline = !fm.fileExists(atPath: localDBURL.path)

        if copiedBaseline {
            guard fm.fileExists(atPath: baselineURL.path) else {
                return "No baseline.db found at \(baselineURL.path). Run `shellout export` on your Mac."
            }
            do {
                try fm.copyItem(at: baselineURL, to: localDBURL)
            } catch {
                return "Failed to copy baseline: \(error.localizedDescription)"
            }
        }

        ensureSyncStateTable()
        ensureDeviceId(freshBaseline: copiedBaseline)
        loadPeerTracking()

        // When the local DB was just created from a baseline, initialize peer tracking
        // to the baseline sequence so we skip changesets already baked into the baseline.
        if copiedBaseline {
            initializePeerTrackingFromBaseline()
        }

        isInitialized = true
        return nil
    }

    /// Starts periodic polling for new changesets.
    func start(interval: TimeInterval = 5.0) {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: interval, repeats: true) { [weak self] _ in
            DispatchQueue.global(qos: .utility).async {
                self?.applyNewChangesets()
            }
        }
        DispatchQueue.global(qos: .utility).async { [weak self] in
            self?.applyNewChangesets()
        }
    }

    /// Stops polling.
    func stop() {
        timer?.invalidate()
        timer = nil
    }

    /// Checks for and applies new changesets from peer devices.
    @discardableResult
    func applyNewChangesets() -> Bool {
        let fm = FileManager.default
        guard fm.fileExists(atPath: icloudSyncDir.path) else { return false }

        guard let peerDirs = try? fm.contentsOfDirectory(at: icloudSyncDir, includingPropertiesForKeys: [.isDirectoryKey])
            .filter({ (try? $0.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory == true })
        else { return false }

        var applied = false
        for peerDir in peerDirs {
            // Skip our own device's changeset directory
            if peerDir.lastPathComponent == deviceId { continue }
            if applyChangesetsFromPeer(peerDir) {
                applied = true
            }
        }

        if applied {
            savePeerTracking()
            DispatchQueue.main.async { [weak self] in
                self?.lastSyncDate = Date()
            }
        }

        return applied
    }

    /// The iCloud sync directory path, for passing to FFI write functions.
    var syncDirPath: String? {
        guard isInitialized else { return nil }
        return icloudSyncDir.path
    }

    // MARK: - Private

    /// Loads or creates a unique device ID for this iOS device.
    ///
    /// When the local DB was just copied from a baseline, the sync_state table may already
    /// contain a device_id belonging to the TUI (the exporting device). If that ID matches
    /// an existing peer directory in iCloud, we know it belongs to another device, so we
    /// generate a fresh UUID for this iOS device.
    private func ensureDeviceId(freshBaseline: Bool) {
        var db: OpaquePointer?
        guard sqlite3_open(localDBURL.path, &db) == SQLITE_OK else { return }
        defer { sqlite3_close(db) }

        // Try to read existing device_id
        var existingId: String?
        let selectSql = "SELECT value FROM sync_state WHERE key = 'device_id'"
        var stmt: OpaquePointer?
        if sqlite3_prepare_v2(db, selectSql, -1, &stmt, nil) == SQLITE_OK {
            if sqlite3_step(stmt) == SQLITE_ROW, let ptr = sqlite3_column_text(stmt, 0) {
                existingId = String(cString: ptr)
            }
        }
        sqlite3_finalize(stmt)

        var needsNewId = existingId == nil

        // If we just copied a baseline, check if the existing ID belongs to a peer
        if freshBaseline, let existing = existingId {
            let peerDir = icloudSyncDir.appendingPathComponent(existing)
            if FileManager.default.fileExists(atPath: peerDir.path) {
                needsNewId = true
            }
        }

        if needsNewId {
            let newId = UUID().uuidString.lowercased()
            let upsertSql = "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('device_id', ?)"
            var upsertStmt: OpaquePointer?
            if sqlite3_prepare_v2(db, upsertSql, -1, &upsertStmt, nil) == SQLITE_OK {
                newId.withCString { ptr in
                    sqlite3_bind_text(upsertStmt, 1, ptr, -1, nil)
                    sqlite3_step(upsertStmt)
                }
            }
            sqlite3_finalize(upsertStmt)
            deviceId = newId
        } else {
            deviceId = existingId
        }
    }

    /// Applies new changesets from a single peer directory. Returns true if any were applied.
    /// Stops on first failure so the failed changeset is retried on the next poll.
    private func applyChangesetsFromPeer(_ peerDir: URL) -> Bool {
        let peerID = peerDir.lastPathComponent
        let lastApplied = peerTracking[peerID] ?? 0

        let changesets = readChangesets(in: peerDir, after: lastApplied)
        guard !changesets.isEmpty else { return false }

        var db: OpaquePointer?
        guard sqlite3_open(localDBURL.path, &db) == SQLITE_OK else { return false }
        defer { sqlite3_close(db) }

        var applied = false
        for (seq, data) in changesets {
            if applyChangeset(data, to: db) {
                peerTracking[peerID] = seq
                applied = true
            } else {
                // Stop on first failure so we retry this changeset next poll
                break
            }
        }
        return applied
    }

    /// Applies a single changeset blob to an open database. Returns true on success.
    private func applyChangeset(_ data: Data, to db: OpaquePointer?) -> Bool {
        data.withUnsafeBytes { (ptr: UnsafeRawBufferPointer) -> Bool in
            guard let baseAddress = ptr.baseAddress else { return false }
            let changeset = UnsafeMutableRawPointer(mutating: baseAddress)
            let rc = sqlite3changeset_apply(
                db,
                Int32(data.count),
                changeset,
                nil,
                { (_, eConflict, _) -> Int32 in
                    if eConflict == SQLITE_CHANGESET_DATA || eConflict == SQLITE_CHANGESET_CONFLICT {
                        return SQLITE_CHANGESET_REPLACE
                    }
                    return SQLITE_CHANGESET_OMIT
                },
                nil
            )
            return rc == SQLITE_OK
        }
    }

    /// Reads changeset files from a peer directory with sequence > afterSeq.
    private func readChangesets(in peerDir: URL, after afterSeq: Int) -> [(Int, Data)] {
        let fm = FileManager.default
        guard let files = try? fm.contentsOfDirectory(atPath: peerDir.path) else { return [] }

        var results: [(Int, Data)] = []
        for file in files.sorted() {
            guard file.hasSuffix(".changeset") else { continue }
            let seqStr = file.replacingOccurrences(of: ".changeset", with: "")
            guard let seq = Int(seqStr), seq > afterSeq else { continue }

            let fileURL = peerDir.appendingPathComponent(file)
            guard let data = try? Data(contentsOf: fileURL), !data.isEmpty else { continue }
            results.append((seq, data))
        }

        return results
    }

    /// Reads the baseline_seq file to determine which changesets are already in the baseline.
    private func readBaselineSeq() -> Int? {
        let seqURL = icloudSyncDir.appendingPathComponent("baseline_seq")
        guard let content = try? String(contentsOf: seqURL, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines),
              let seq = Int(content) else {
            return nil
        }
        return seq
    }

    /// After copying a fresh baseline, set all peer tracking cursors to baseline_seq
    /// so we skip changesets that are already baked into the baseline database.
    private func initializePeerTrackingFromBaseline() {
        guard let baselineSeq = readBaselineSeq() else { return }
        let fm = FileManager.default

        guard let peerDirs = try? fm.contentsOfDirectory(at: icloudSyncDir, includingPropertiesForKeys: [.isDirectoryKey])
            .filter({ (try? $0.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory == true })
        else { return }

        for peerDir in peerDirs {
            let peerID = peerDir.lastPathComponent
            peerTracking[peerID] = baselineSeq
        }
        savePeerTracking()
    }

    // MARK: - Peer Tracking (SQLite-backed)

    /// Ensures the sync_state table exists in the local database.
    private func ensureSyncStateTable() {
        var db: OpaquePointer?
        guard sqlite3_open(localDBURL.path, &db) == SQLITE_OK else { return }
        defer { sqlite3_close(db) }

        let sql = "CREATE TABLE IF NOT EXISTS sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL)"
        sqlite3_exec(db, sql, nil, nil, nil)
    }

    /// Loads peer tracking state from the local SQLite database.
    private func loadPeerTracking() {
        var db: OpaquePointer?
        guard sqlite3_open_v2(localDBURL.path, &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else { return }
        defer { sqlite3_close(db) }

        let sql = "SELECT key, value FROM sync_state WHERE key LIKE '%_last_applied'"
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else { return }
        defer { sqlite3_finalize(stmt) }

        while sqlite3_step(stmt) == SQLITE_ROW {
            guard let keyPtr = sqlite3_column_text(stmt, 0),
                  let valPtr = sqlite3_column_text(stmt, 1) else { continue }
            let key = String(cString: keyPtr)
            let value = String(cString: valPtr)
            // Key format: "<peer_id>_last_applied"
            let peerID = String(key.dropLast("_last_applied".count))
            if let seq = Int(value) {
                peerTracking[peerID] = seq
            }
        }
    }

    /// Saves peer tracking state to the local SQLite database.
    private func savePeerTracking() {
        var db: OpaquePointer?
        guard sqlite3_open(localDBURL.path, &db) == SQLITE_OK else { return }
        defer { sqlite3_close(db) }

        let sql = "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?, ?)"
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else { return }
        defer { sqlite3_finalize(stmt) }

        for (peerID, seq) in peerTracking {
            let key = "\(peerID)_last_applied"
            let value = String(seq)
            key.withCString { keyPtr in
                value.withCString { valPtr in
                    sqlite3_bind_text(stmt, 1, keyPtr, -1, nil)
                    sqlite3_bind_text(stmt, 2, valPtr, -1, nil)
                    sqlite3_step(stmt)
                    sqlite3_reset(stmt)
                }
            }
        }
    }
}

/// Returns the local persistent database URL in the app sandbox.
func shelloutLocalDBURL() -> URL {
    let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first!
    let dir = appSupport.appendingPathComponent("Shellout")
    try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    return dir.appendingPathComponent("transactions.db")
}
