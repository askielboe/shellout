import Foundation
import Combine

/// Polls for and applies incoming changesets from iCloud Drive.
final class SyncService: ObservableObject {
    @Published var lastSyncDate: Date?
    @Published var isInitialized: Bool = false

    private let localDBURL: URL
    private let icloudSyncDir: URL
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
    func setup() -> Bool {
        let fm = FileManager.default
        let baselineURL = icloudSyncDir.appendingPathComponent("baseline.db")

        if !fm.fileExists(atPath: localDBURL.path) {
            guard fm.fileExists(atPath: baselineURL.path) else {
                return false
            }
            do {
                try fm.copyItem(at: baselineURL, to: localDBURL)
            } catch {
                return false
            }
        }

        loadPeerTracking()
        isInitialized = true
        return true
    }

    /// Starts periodic polling for new changesets.
    func start(interval: TimeInterval = 5.0) {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: interval, repeats: true) { [weak self] _ in
            self?.applyNewChangesets()
        }
        applyNewChangesets()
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

    // MARK: - Private

    /// Applies all new changesets from a single peer directory. Returns true if any were applied.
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

    /// Loads peer tracking state from UserDefaults.
    private func loadPeerTracking() {
        if let saved = UserDefaults.standard.dictionary(forKey: "syncPeerTracking") as? [String: Int] {
            peerTracking = saved
        }
    }

    /// Saves peer tracking state to UserDefaults.
    private func savePeerTracking() {
        UserDefaults.standard.set(peerTracking, forKey: "syncPeerTracking")
    }
}

/// Returns the iCloud Drive sync directory URL, or nil if unavailable.
func shelloutICloudSyncDir() -> URL? {
    // On iOS, iCloud Drive files are accessed via the ubiquity container
    if let containerURL = FileManager.default.url(forUbiquityContainerIdentifier: nil) {
        return containerURL.appendingPathComponent("Documents/Shellout/sync")
    }

    // Fallback for macOS or simulator
    guard let home = ProcessInfo.processInfo.environment["HOME"] else {
        return nil
    }
    return URL(fileURLWithPath: home)
        .appendingPathComponent("Library/Mobile Documents/com~apple~CloudDocs/Shellout/sync")
}

/// Returns the local persistent database URL in the app sandbox.
func shelloutLocalDBURL() -> URL {
    let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first!
    let dir = appSupport.appendingPathComponent("Shellout")
    try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    return dir.appendingPathComponent("transactions.db")
}
