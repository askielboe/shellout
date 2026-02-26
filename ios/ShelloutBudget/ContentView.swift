import SwiftUI
import UniformTypeIdentifiers

/// Root view: shows file picker on first launch, budget list once DB is selected.
struct ContentView: View {
    @State private var bookmarkData: Data? = UserDefaults.standard.data(forKey: "dbBookmark")
    @State private var resolvedURL: URL?
    @State private var showFilePicker = false
    @State private var errorMessage: String?

    var body: some View {
        Group {
            if let url = resolvedURL {
                BudgetListView(databaseURL: url, onReset: resetBookmark)
            } else {
                selectDatabaseView
            }
        }
        .onAppear(perform: resolveBookmark)
    }

    private var selectDatabaseView: some View {
        VStack(spacing: 24) {
            Image(systemName: "chart.bar.doc.horizontal")
                .font(.system(size: 64))
                .foregroundStyle(.secondary)

            Text("Shellout Budget")
                .font(.title)
                .fontWeight(.semibold)

            Text("Select your Shellout database to view budget categories.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 40)

            Button {
                showFilePicker = true
            } label: {
                Label("Select Database", systemImage: "folder")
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
            } catch {
                errorMessage = "Failed to save bookmark: \(error.localizedDescription)"
            }

        case .failure(let error):
            errorMessage = error.localizedDescription
        }
    }

    private func resolveBookmark() {
        guard let data = bookmarkData else { return }
        do {
            var isStale = false
            let url = try URL(
                resolvingBookmarkData: data,
                options: [],
                relativeTo: nil,
                bookmarkDataIsStale: &isStale
            )
            guard url.startAccessingSecurityScopedResource() else {
                errorMessage = "Could not access database. Try selecting again."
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
        } catch {
            errorMessage = "Bookmark expired. Please select the database again."
            bookmarkData = nil
            UserDefaults.standard.removeObject(forKey: "dbBookmark")
        }
    }

    private func resetBookmark() {
        resolvedURL?.stopAccessingSecurityScopedResource()
        resolvedURL = nil
        bookmarkData = nil
        UserDefaults.standard.removeObject(forKey: "dbBookmark")
    }
}
