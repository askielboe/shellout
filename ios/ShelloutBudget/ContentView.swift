import SwiftUI
import UniformTypeIdentifiers

/// Root view: auto-syncs from iCloud Drive, with file picker as fallback.
struct ContentView: View {
    @StateObject private var syncService: SyncService = {
        let localDB = shelloutLocalDBURL()
        let syncDir = shelloutICloudSyncDir() ?? URL(fileURLWithPath: "/nonexistent")
        return SyncService(localDBURL: localDB, icloudSyncDir: syncDir)
    }()

    @State private var mode: AppMode = .loading
    @State private var showFilePicker = false
    @State private var errorMessage: String?

    // Legacy bookmark support for manual file picker
    @State private var bookmarkData: Data? = UserDefaults.standard.data(forKey: "dbBookmark")
    @State private var resolvedURL: URL?

    enum AppMode {
        case loading
        case synced       // Using iCloud sync (local DB + SyncService)
        case legacy(URL)  // Using direct file access (legacy bookmark)
        case selectDB     // No database found
    }

    var body: some View {
        Group {
            switch mode {
            case .loading:
                ProgressView("Setting up...")
                    .onAppear(perform: initialize)
            case .synced:
                BudgetListView(
                    databaseURL: shelloutLocalDBURL(),
                    syncService: syncService,
                    onReset: resetToSelection
                )
            case .legacy(let url):
                BudgetListView(
                    databaseURL: url,
                    syncService: syncService,
                    onReset: resetToSelection
                )
            case .selectDB:
                selectDatabaseView
            }
        }
    }

    private func initialize() {
        // Try iCloud sync first
        if shelloutICloudSyncDir() != nil && syncService.setup() == nil {
            syncService.start()
            mode = .synced
            return
        }

        // Fall back to legacy bookmark
        if let data = bookmarkData {
            do {
                var isStale = false
                let url = try URL(
                    resolvingBookmarkData: data,
                    options: [],
                    relativeTo: nil,
                    bookmarkDataIsStale: &isStale
                )
                guard url.startAccessingSecurityScopedResource() else {
                    mode = .selectDB
                    return
                }
                if isStale {
                    let newData = try url.bookmarkData(
                        includingResourceValuesForKeys: nil,
                        relativeTo: nil
                    )
                    UserDefaults.standard.set(newData, forKey: "dbBookmark")
                    bookmarkData = newData
                }
                resolvedURL = url
                mode = .legacy(url)
                return
            } catch {
                bookmarkData = nil
                UserDefaults.standard.removeObject(forKey: "dbBookmark")
            }
        }

        mode = .selectDB
    }

    private var selectDatabaseView: some View {
        VStack(spacing: 24) {
            Image(systemName: "chart.bar.doc.horizontal")
                .font(.system(size: 64))
                .foregroundStyle(.secondary)

            Text("Shellout Budget")
                .font(.title)
                .fontWeight(.semibold)

            Text("Run `shellout export` on your Mac to sync your budget via iCloud Drive.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 40)

            Button {
                // Retry iCloud sync setup
                if let error = syncService.setup() {
                    errorMessage = error
                } else {
                    errorMessage = nil
                    syncService.start()
                    mode = .synced
                }
            } label: {
                Label("Retry iCloud Sync", systemImage: "arrow.clockwise")
                    .font(.headline)
                    .padding(.horizontal, 24)
                    .padding(.vertical, 12)
            }
            .buttonStyle(.borderedProminent)

            Button {
                showFilePicker = true
            } label: {
                Label("Select Database Manually", systemImage: "folder")
                    .font(.subheadline)
                    .padding(.horizontal, 24)
                    .padding(.vertical, 8)
            }
            .buttonStyle(.bordered)

            if let errorMessage {
                Text(errorMessage)
                    .font(.caption)
                    .foregroundStyle(.red)
                    .padding(.horizontal, 40)
            }
        }
        .fileImporter(
            isPresented: $showFilePicker,
            allowedContentTypes: [UTType(filenameExtension: "db") ?? .database],
            allowsMultipleSelection: false
        ) { result in
            handleFileSelection(result)
        }
    }

    private func handleFileSelection(_ result: Result<[URL], Error>) {
        switch result {
        case .success(let urls):
            guard let url = urls.first else { return }
            guard url.startAccessingSecurityScopedResource() else {
                errorMessage = "Could not access selected file."
                return
            }
            defer { url.stopAccessingSecurityScopedResource() }

            do {
                let data = try url.bookmarkData(
                    includingResourceValuesForKeys: nil,
                    relativeTo: nil
                )
                UserDefaults.standard.set(data, forKey: "dbBookmark")
                bookmarkData = data
                resolvedURL = url
                errorMessage = nil
                mode = .legacy(url)
            } catch {
                errorMessage = "Failed to save bookmark: \(error.localizedDescription)"
            }

        case .failure(let error):
            errorMessage = error.localizedDescription
        }
    }

    private func resetToSelection() {
        syncService.stop()
        resolvedURL?.stopAccessingSecurityScopedResource()
        resolvedURL = nil
        bookmarkData = nil
        UserDefaults.standard.removeObject(forKey: "dbBookmark")

        // Delete the local database so the next setup re-copies from the baseline
        let localDB = shelloutLocalDBURL()
        try? FileManager.default.removeItem(at: localDB)

        mode = .selectDB
    }
}
