import SwiftUI
import UniformTypeIdentifiers

/// Root view: lets user pick the iCloud Drive sync folder via a folder picker.
struct ContentView: View {
    @State private var syncService: SyncService?

    @State private var mode: AppMode = .loading
    @State private var showSyncFolderPicker = false
    @State private var errorMessage: String?

    // Sync folder bookmark
    @State private var syncFolderURL: URL?

    enum AppMode {
        case loading
        case synced    // Using iCloud sync (local DB + SyncService)
        case selectDB  // No sync folder configured
    }

    var body: some View {
        Group {
            switch mode {
            case .loading:
                ProgressView("Setting up...")
                    .onAppear(perform: initialize)
            case .synced:
                if let syncService {
                    BudgetListView(
                        databaseURL: shelloutLocalDBURL(),
                        syncService: syncService,
                        onReset: resetToSelection
                    )
                }
            case .selectDB:
                selectDatabaseView
            }
        }
    }

    private func initialize() {
        // Clear any legacy DB bookmark from previous versions
        UserDefaults.standard.removeObject(forKey: "dbBookmark")

        // Try to restore sync folder bookmark
        if let data = UserDefaults.standard.data(forKey: "syncFolderBookmark") {
            if let url = restoreSyncFolderBookmark(data) {
                syncFolderURL = url
                let service = SyncService(localDBURL: shelloutLocalDBURL(), icloudSyncDir: url)
                syncService = service
                if service.setup() == nil {
                    service.start()
                    mode = .synced
                    return
                }
                // Bookmark resolved but setup failed — fall through to selection
                url.stopAccessingSecurityScopedResource()
                syncFolderURL = nil
            }
            // Bookmark stale or invalid — clear it
            UserDefaults.standard.removeObject(forKey: "syncFolderBookmark")
        }

        mode = .selectDB
    }

    /// Restores a security-scoped bookmark for the sync folder. Returns the URL if successful.
    private func restoreSyncFolderBookmark(_ data: Data) -> URL? {
        do {
            var isStale = false
            let url = try URL(
                resolvingBookmarkData: data,
                options: [],
                relativeTo: nil,
                bookmarkDataIsStale: &isStale
            )
            guard url.startAccessingSecurityScopedResource() else { return nil }
            if isStale {
                if let newData = try? url.bookmarkData(
                    includingResourceValuesForKeys: nil,
                    relativeTo: nil
                ) {
                    UserDefaults.standard.set(newData, forKey: "syncFolderBookmark")
                }
            }
            return url
        } catch {
            return nil
        }
    }

    private var selectDatabaseView: some View {
        VStack(spacing: 24) {
            Image(systemName: "chart.bar.doc.horizontal")
                .font(.system(size: 64))
                .foregroundStyle(.secondary)

            Text("Shellout Budget")
                .font(.title)
                .fontWeight(.semibold)

            Text("Run `shellout export` on your Mac, then select the sync folder from iCloud Drive.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 40)

            Button {
                showSyncFolderPicker = true
            } label: {
                Label("Select Sync Folder", systemImage: "folder.badge.gearshape")
                    .font(.headline)
                    .padding(.horizontal, 24)
                    .padding(.vertical, 12)
            }
            .buttonStyle(.borderedProminent)

            if let errorMessage {
                Text(errorMessage)
                    .font(.caption)
                    .foregroundStyle(.red)
                    .padding(.horizontal, 40)
            }
        }
        .fileImporter(
            isPresented: $showSyncFolderPicker,
            allowedContentTypes: [.folder],
            allowsMultipleSelection: false
        ) { result in
            handleSyncFolderSelection(result)
        }
    }

    private func handleSyncFolderSelection(_ result: Result<[URL], Error>) {
        switch result {
        case .success(let urls):
            guard let url = urls.first else { return }
            guard url.startAccessingSecurityScopedResource() else {
                errorMessage = "Could not access selected folder."
                return
            }

            do {
                let data = try url.bookmarkData(
                    includingResourceValuesForKeys: nil,
                    relativeTo: nil
                )
                UserDefaults.standard.set(data, forKey: "syncFolderBookmark")
            } catch {
                url.stopAccessingSecurityScopedResource()
                errorMessage = "Failed to save bookmark: \(error.localizedDescription)"
                return
            }

            syncFolderURL = url
            let service = SyncService(localDBURL: shelloutLocalDBURL(), icloudSyncDir: url)
            syncService = service

            if let error = service.setup() {
                errorMessage = error
                url.stopAccessingSecurityScopedResource()
                syncFolderURL = nil
                UserDefaults.standard.removeObject(forKey: "syncFolderBookmark")
            } else {
                errorMessage = nil
                service.start()
                mode = .synced
            }

        case .failure(let error):
            errorMessage = error.localizedDescription
        }
    }

    private func resetToSelection() {
        syncService?.stop()
        syncService = nil

        syncFolderURL?.stopAccessingSecurityScopedResource()
        syncFolderURL = nil
        UserDefaults.standard.removeObject(forKey: "syncFolderBookmark")

        // Delete the local database so the next setup re-copies from the baseline
        let localDB = shelloutLocalDBURL()
        try? FileManager.default.removeItem(at: localDB)

        mode = .selectDB
    }
}
