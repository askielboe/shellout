use super::*;

#[test]
fn test_format_relative_time_just_now() {
    let now = Local::now();
    assert_eq!(format_relative_time(now), "just now");
}

#[test]
fn test_format_relative_time_minutes() {
    let timestamp = Local::now() - chrono::Duration::minutes(5);
    assert_eq!(format_relative_time(timestamp), "5m ago");
}

#[test]
fn test_format_relative_time_hours() {
    let timestamp = Local::now() - chrono::Duration::hours(3);
    assert_eq!(format_relative_time(timestamp), "3h ago");
}

#[test]
fn test_format_relative_time_days() {
    let timestamp = Local::now() - chrono::Duration::days(2);
    assert_eq!(format_relative_time(timestamp), "2d ago");
}

#[test]
fn test_sync_state_default() {
    let state = ImportState::default();
    assert!(matches!(state.status, ImportStatus::Idle));
    assert!(state.last_sync.is_none());
    assert!(!state.is_syncing());
}

#[test]
fn test_sync_state_set_syncing() {
    let mut state = ImportState::with_last_sync(None);
    state.set_syncing();
    assert!(state.is_syncing());
}

#[test]
fn test_sync_state_set_success() {
    let mut state = ImportState::with_last_sync(None);
    state.set_syncing();
    state.set_success(42);
    assert!(!state.is_syncing());
    assert!(state.last_sync.is_some());
    if let ImportStatus::Success { imported, .. } = state.status {
        assert_eq!(imported, 42);
    } else {
        panic!("Expected Success status");
    }
}

#[test]
fn test_sync_state_set_error() {
    let mut state = ImportState::with_last_sync(None);
    state.set_syncing();
    state.set_error("Network error".to_string());
    assert!(!state.is_syncing());
    if let ImportStatus::Error { message } = &state.status {
        assert_eq!(message, "Network error");
    } else {
        panic!("Expected Error status");
    }
}

#[test]
fn test_sync_state_with_last_sync_timestamp() {
    let timestamp = Local::now() - chrono::Duration::hours(1);
    let state = ImportState::with_last_sync(Some(timestamp));
    assert!(matches!(state.status, ImportStatus::Success { .. }));
    assert!(state.last_sync.is_some());
    assert!(!state.is_syncing());
}

#[test]
fn test_sync_status_clone() {
    let status = ImportStatus::Success {
        timestamp: Local::now(),
        imported: 10,
    };
    let cloned = status.clone();
    if let ImportStatus::Success { imported, .. } = cloned {
        assert_eq!(imported, 10);
    } else {
        panic!("Expected Success status");
    }
}

#[test]
fn test_format_relative_time_boundary_59_seconds() {
    let timestamp = Local::now() - chrono::Duration::seconds(59);
    assert_eq!(format_relative_time(timestamp), "just now");
}

#[test]
fn test_format_relative_time_boundary_60_seconds() {
    let timestamp = Local::now() - chrono::Duration::seconds(60);
    assert_eq!(format_relative_time(timestamp), "1m ago");
}

#[test]
fn test_format_relative_time_boundary_59_minutes() {
    let timestamp = Local::now() - chrono::Duration::minutes(59);
    assert_eq!(format_relative_time(timestamp), "59m ago");
}

#[test]
fn test_format_relative_time_boundary_60_minutes() {
    let timestamp = Local::now() - chrono::Duration::minutes(60);
    assert_eq!(format_relative_time(timestamp), "1h ago");
}

#[test]
fn test_format_relative_time_boundary_23_hours() {
    let timestamp = Local::now() - chrono::Duration::hours(23);
    assert_eq!(format_relative_time(timestamp), "23h ago");
}

#[test]
fn test_format_relative_time_boundary_24_hours() {
    let timestamp = Local::now() - chrono::Duration::hours(24);
    assert_eq!(format_relative_time(timestamp), "1d ago");
}

#[test]
fn test_format_relative_time_multiple_days() {
    let timestamp = Local::now() - chrono::Duration::days(7);
    assert_eq!(format_relative_time(timestamp), "7d ago");
}
