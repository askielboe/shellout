import SwiftUI
import Security

/// Root view: connects to shellout-server via URL + API key, then shows app tabs.
struct ContentView: View {
    @State private var syncService: SyncService?

    @State private var mode: AppMode = .loading
    @State private var errorMessage: String?

    // Config form state
    @State private var serverURL: String = ""
    @State private var apiKey: String = ""
    @State private var isConnecting: Bool = false

    enum AppMode {
        case loading
        case synced
        case configure
    }

    var body: some View {
        Group {
            switch mode {
            case .loading:
                ProgressView("Setting up...")
                    .task { await initialize() }
            case .synced:
                if let syncService {
                    SyncedRootView(
                        databaseURL: shelloutLocalDBURL(),
                        syncService: syncService,
                        onReset: resetToConfiguration
                    )
                }
            case .configure:
                configureView
            }
        }
    }

    private func initialize() async {
        // Try to restore saved config
        if let savedURL = UserDefaults.standard.string(forKey: "serverURL"),
           let savedKey = KeychainHelper.loadAPIKey() {
            let config = SyncConfig(serverURL: savedURL, apiKey: savedKey)
            let service = SyncService(config: config)
            syncService = service

            if let error = await service.setup() {
                errorMessage = error
                mode = .configure
                return
            }

            service.start()
            mode = .synced
            return
        }

        mode = .configure
    }

    // MARK: - Configuration View

    private var configureView: some View {
        VStack(spacing: 24) {
            Image(systemName: "chart.bar.doc.horizontal")
                .font(.system(size: 64))
                .foregroundStyle(.secondary)

            Text("Shellout Budget")
                .font(.title)
                .fontWeight(.semibold)

            Text("Enter your shellout-server URL and API key to sync.")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 40)

            VStack(spacing: 12) {
                TextField("Server URL", text: $serverURL)
                    #if os(iOS)
                    .keyboardType(.URL)
                    .textInputAutocapitalization(.never)
                    #endif
                    .autocorrectionDisabled()
                    .textFieldStyle(.roundedBorder)
                    .padding(.horizontal, 40)

                SecureField("API Key", text: $apiKey)
                    #if os(iOS)
                    .textInputAutocapitalization(.never)
                    #endif
                    .autocorrectionDisabled()
                    .textFieldStyle(.roundedBorder)
                    .padding(.horizontal, 40)
            }

            Button {
                Task { await connect() }
            } label: {
                if isConnecting {
                    ProgressView()
                        .padding(.horizontal, 24)
                        .padding(.vertical, 12)
                } else {
                    Label("Connect", systemImage: "link")
                        .font(.headline)
                        .padding(.horizontal, 24)
                        .padding(.vertical, 12)
                }
            }
            .buttonStyle(.borderedProminent)
            .disabled(serverURL.isEmpty || apiKey.isEmpty || isConnecting)

            if let errorMessage {
                Text(errorMessage)
                    .font(.caption)
                    .foregroundStyle(.red)
                    .padding(.horizontal, 40)
            }
        }
    }

    private func connect() async {
        isConnecting = true
        errorMessage = nil

        let config = SyncConfig(serverURL: serverURL, apiKey: apiKey)
        let service = SyncService(config: config)
        syncService = service

        if let error = await service.setup() {
            errorMessage = error
            isConnecting = false
            return
        }

        // Save config on success
        UserDefaults.standard.set(serverURL, forKey: "serverURL")
        KeychainHelper.saveAPIKey(apiKey)

        service.start()
        isConnecting = false
        mode = .synced
    }

    private func resetToConfiguration() {
        syncService?.stop()
        syncService = nil

        // Clear saved config
        UserDefaults.standard.removeObject(forKey: "serverURL")
        KeychainHelper.deleteAPIKey()

        // Delete the local database
        let localDB = shelloutLocalDBURL()
        try? FileManager.default.removeItem(at: localDB)

        errorMessage = nil
        serverURL = ""
        apiKey = ""
        mode = .configure
    }
}

// MARK: - Keychain Helper

/// Stores and retrieves the API key in the system Keychain.
enum KeychainHelper {
    private static let service = "com.shellout.sync"
    private static let account = "api_key"

    @discardableResult
    static func saveAPIKey(_ key: String) -> Bool {
        deleteAPIKey()
        let data = Data(key.utf8)
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecValueData as String: data,
        ]
        let status = SecItemAdd(query as CFDictionary, nil)
        return status == errSecSuccess
    }

    static func loadAPIKey() -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        guard status == errSecSuccess, let data = result as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    @discardableResult
    static func deleteAPIKey() -> Bool {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        let status = SecItemDelete(query as CFDictionary)
        return status == errSecSuccess || status == errSecItemNotFound
    }
}
