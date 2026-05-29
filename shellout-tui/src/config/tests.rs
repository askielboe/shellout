
use super::*;

#[test]
fn test_default_config() {
    let config = LocalConfig::default();
    assert!(config.server_url.is_none());
    assert!(config.server_api_key.is_none());
    assert_eq!(config.panel_sizes(), (30, 40));
    assert!(config.server_config().is_none());
    assert!(config.last_sync_time().is_none());
}

#[test]
fn test_server_config() {
    let config = LocalConfig {
        server_url: Some("http://localhost:3000".into()),
        server_api_key: Some("secret".into()),
        ..Default::default()
    };
    let (url, key) = config.server_config().unwrap();
    assert_eq!(url, "http://localhost:3000");
    assert_eq!(key, "secret");
}

#[test]
fn test_server_config_empty_values() {
    let config = LocalConfig {
        server_url: Some(String::new()),
        server_api_key: Some("secret".into()),
        ..Default::default()
    };
    assert!(config.server_config().is_none());
}

#[test]
fn test_roundtrip_toml() {
    let config = LocalConfig {
        server_url: Some("http://localhost:3000".into()),
        server_api_key: Some("abc123".into()),
        left_panel_width: Some(25),
        right_panel_width: Some(45),
        spiir_username: Some("user@example.com".into()),
        spiir_password: Some("pass".into()),
        last_sync: Some("2025-12-01T10:00:00+01:00".into()),
    };
    let toml_str = toml::to_string_pretty(&config).unwrap();
    let parsed: LocalConfig = toml::from_str(&toml_str).unwrap();
    assert_eq!(parsed.server_url, config.server_url);
    assert_eq!(parsed.server_api_key, config.server_api_key);
    assert_eq!(parsed.left_panel_width, config.left_panel_width);
    assert_eq!(parsed.right_panel_width, config.right_panel_width);
}

#[test]
fn test_last_sync_time() {
    let config = LocalConfig {
        last_sync: Some("2025-12-01T10:00:00+01:00".into()),
        ..Default::default()
    };
    assert!(config.last_sync_time().is_some());

    let config = LocalConfig {
        last_sync: Some("invalid".into()),
        ..Default::default()
    };
    assert!(config.last_sync_time().is_none());
}
