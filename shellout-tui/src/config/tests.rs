use super::*;

#[test]
fn test_default_config() {
    let config = LocalConfig::default();
    assert!(config.db_path.is_none());
    assert_eq!(config.panel_sizes(), (30, 40));
    assert!(config.last_sync_time().is_none());
    // db_path() falls back to the platform default when nothing is set.
    assert!(config.db_path().is_ok());
}

#[test]
fn test_db_path_uses_configured_value_when_present() {
    let config = LocalConfig {
        db_path: Some("/tmp/shellout-test.db".into()),
        ..Default::default()
    };
    assert_eq!(
        config.db_path().unwrap(),
        PathBuf::from("/tmp/shellout-test.db")
    );
}

#[test]
fn test_db_path_empty_string_falls_back_to_default() {
    let config = LocalConfig {
        db_path: Some(String::new()),
        ..Default::default()
    };
    let resolved = config.db_path().unwrap();
    assert!(resolved.ends_with("transactions.db"));
}

#[test]
fn test_roundtrip_toml() {
    let config = LocalConfig {
        db_path: Some("/tmp/shellout-test.db".into()),
        left_panel_width: Some(25),
        right_panel_width: Some(45),
        synci_token: Some("op://Private/Synci/API Tokens/shellout".into()),
        synci_import_after: Some("2026-05-29".into()),
        synci_exclude_accounts: vec!["Budget".into()],
        last_sync: Some("2025-12-01T10:00:00+01:00".into()),
    };
    let toml_str = toml::to_string_pretty(&config).unwrap();
    let parsed: LocalConfig = toml::from_str(&toml_str).unwrap();
    assert_eq!(parsed.db_path, config.db_path);
    assert_eq!(parsed.left_panel_width, config.left_panel_width);
    assert_eq!(parsed.right_panel_width, config.right_panel_width);
    assert_eq!(parsed.synci_token, config.synci_token);
    assert_eq!(parsed.synci_import_after, config.synci_import_after);
    assert_eq!(parsed.synci_exclude_accounts, config.synci_exclude_accounts);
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
