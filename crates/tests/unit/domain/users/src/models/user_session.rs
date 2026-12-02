//! Unit tests for UserSession struct

use chrono::Utc;
use systemprompt_identifiers::SessionId;
use systemprompt_test_fixtures::unique_user_id;
use systemprompt_users::UserSession;

#[test]
fn user_session_creation() {
    let session = UserSession {
        session_id: SessionId::new("session-123".to_string()),
        user_id: Some(unique_user_id("user-session")),
        ip_address: Some("192.168.1.1".to_string()),
        user_agent: Some("Mozilla/5.0".to_string()),
        device_type: Some("desktop".to_string()),
        started_at: Some(Utc::now()),
        last_activity_at: Some(Utc::now()),
        ended_at: None,
        expires_at: None,
        revoked_at: None,
        session_source: None,
        request_count: 0,
    };
    session.user_id.expect("expected Some value");
    assert!(session.ended_at.is_none());
}

#[test]
fn user_session_debug() {
    let session = UserSession {
        session_id: SessionId::new("session-123".to_string()),
        user_id: None,
        ip_address: None,
        user_agent: None,
        device_type: None,
        started_at: None,
        last_activity_at: None,
        ended_at: None,
        expires_at: None,
        revoked_at: None,
        session_source: None,
        request_count: 0,
    };
    assert!(format!("{:?}", session).contains("UserSession"));
}

#[test]
fn user_session_active_when_ended_at_none() {
    let session = UserSession {
        session_id: SessionId::new("session-123".to_string()),
        user_id: Some(unique_user_id("user-session")),
        ip_address: None,
        user_agent: None,
        device_type: None,
        started_at: Some(Utc::now()),
        last_activity_at: Some(Utc::now()),
        ended_at: None,
        expires_at: None,
        revoked_at: None,
        session_source: None,
        request_count: 0,
    };
    assert!(session.ended_at.is_none());
}

#[test]
fn user_session_ended_when_ended_at_set() {
    let session = UserSession {
        session_id: SessionId::new("session-123".to_string()),
        user_id: Some(unique_user_id("user-session")),
        ip_address: None,
        user_agent: None,
        device_type: None,
        started_at: Some(Utc::now()),
        last_activity_at: Some(Utc::now()),
        ended_at: Some(Utc::now()),
        expires_at: None,
        revoked_at: None,
        session_source: None,
        request_count: 0,
    };
    session.ended_at.expect("expected Some value");
}

#[test]
fn user_session_anonymous_when_user_id_none() {
    let session = UserSession {
        session_id: SessionId::new("session-anon".to_string()),
        user_id: None,
        ip_address: Some("127.0.0.1".to_string()),
        user_agent: None,
        device_type: None,
        started_at: Some(Utc::now()),
        last_activity_at: None,
        ended_at: None,
        expires_at: None,
        revoked_at: None,
        session_source: None,
        request_count: 0,
    };
    assert!(session.user_id.is_none());
}
