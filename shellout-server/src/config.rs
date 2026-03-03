use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// Server configuration loaded from environment variables.
pub struct Config {
    /// Path to the SQLite database file.
    pub db_path: String,
    /// Bearer token required for API access.
    pub api_key: String,
    /// Address to bind the HTTP server to.
    pub bind_addr: String,
    /// Optional Spiir username for bank sync.
    pub spiir_username: Option<String>,
    /// Optional Spiir password for bank sync.
    pub spiir_password: Option<String>,
}

impl Config {
    /// Loads configuration from environment variables.
    ///
    /// - `SHELLOUT_DB_PATH` — database file (default: `./shellout.db`)
    /// - `SHELLOUT_API_KEY` — required bearer token
    /// - `SHELLOUT_BIND` — listen address (default: `0.0.0.0:3000`)
    pub fn from_env() -> Result<Self, String> {
        let db_path =
            std::env::var("SHELLOUT_DB_PATH").unwrap_or_else(|_| "./shellout.db".to_string());
        let api_key = std::env::var("SHELLOUT_API_KEY")
            .map_err(|_| "SHELLOUT_API_KEY environment variable is required".to_string())?;
        let bind_addr =
            std::env::var("SHELLOUT_BIND").unwrap_or_else(|_| "0.0.0.0:3000".to_string());
        let spiir_username = std::env::var("SPIIR_USERNAME").ok();
        let spiir_password = std::env::var("SPIIR_PASSWORD").ok();
        Ok(Self {
            db_path,
            api_key,
            bind_addr,
            spiir_username,
            spiir_password,
        })
    }
}

/// Generates a cryptographically random 32-byte base64url-encoded API key.
pub fn generate_api_key() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("failed to generate random bytes");
    URL_SAFE_NO_PAD.encode(bytes)
}
