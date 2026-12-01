//! Unit tests for UserApiKey and NewApiKey models.

use chrono::{Duration, Utc};
use systemprompt_identifiers::{ApiKeyId, UserId};
use systemprompt_users::{NewApiKey, UserApiKey};

fn make_api_key(revoked: bool, expires_at: Option<chrono::DateTime<Utc>>) -> UserApiKey {
    UserApiKey {
        id: ApiKeyId::new("key-001"),
        user_id: UserId::new("user-001"),
        name: "my-key".to_string(),
        key_prefix: "sp-live-aabbcc".to_string(),
        key_hash: "deadbeef".repeat(8),
        created_at: Some(Utc::now()),
        last_used_at: None,
        expires_at,
        revoked_at: if revoked { Some(Utc::now()) } else { None },
        limits: systemprompt_users::ApiKeyLimits::default(),
        scopes: Vec::new(),
        purpose: None,
        kind: systemprompt_users::ApiKeyKind::User,
        issued_by: None,
    }
}

mod is_active_tests {
    use super::*;

    #[test]
    fn active_when_not_revoked_and_no_expiry() {
        let key = make_api_key(false, None);
        assert!(key.is_active(Utc::now()));
    }

    #[test]
    fn active_when_not_revoked_and_future_expiry() {
        let key = make_api_key(false, Some(Utc::now() + Duration::hours(1)));
        assert!(key.is_active(Utc::now()));
    }

    #[test]
    fn inactive_when_revoked() {
        let key = make_api_key(true, None);
        assert!(!key.is_active(Utc::now()));
    }

    #[test]
    fn inactive_when_revoked_even_with_future_expiry() {
        let key = make_api_key(true, Some(Utc::now() + Duration::hours(1)));
        assert!(!key.is_active(Utc::now()));
    }

    #[test]
    fn inactive_when_expiry_in_past() {
        let key = make_api_key(false, Some(Utc::now() - Duration::seconds(1)));
        assert!(!key.is_active(Utc::now()));
    }

    #[test]
    fn inactive_at_exact_expiry_time() {
        let expiry = Utc::now();
        let key = make_api_key(false, Some(expiry));
        assert!(!key.is_active(expiry));
    }

    #[test]
    fn active_one_second_before_expiry() {
        let expiry = Utc::now() + Duration::seconds(1);
        let key = make_api_key(false, Some(expiry));
        let check_at = expiry - Duration::milliseconds(500);
        assert!(key.is_active(check_at));
    }

    #[test]
    fn expired_key_that_was_also_revoked() {
        let key = make_api_key(true, Some(Utc::now() - Duration::hours(24)));
        assert!(!key.is_active(Utc::now()));
    }
}

mod api_key_struct_tests {
    use super::*;

    #[test]
    fn debug_includes_name() {
        let key = make_api_key(false, None);
        let s = format!("{:?}", key);
        assert!(s.contains("UserApiKey"));
        assert!(s.contains("my-key"));
    }

    #[test]
    fn serde_round_trip() {
        let key = make_api_key(false, Some(Utc::now() + Duration::days(1)));
        let json = serde_json::to_string(&key).expect("serialize");
        let decoded: UserApiKey = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(key.name, decoded.name);
        assert_eq!(key.key_prefix, decoded.key_prefix);
    }

    #[test]
    fn serde_revoked_at_null_when_active() {
        let key = make_api_key(false, None);
        let json = serde_json::to_string(&key).expect("serialize");
        assert!(json.contains("\"revoked_at\":null"));
    }

    #[test]
    fn last_used_at_none_by_default() {
        let key = make_api_key(false, None);
        assert!(key.last_used_at.is_none());
    }
}

mod new_api_key_tests {
    use super::*;

    #[test]
    fn new_api_key_exposes_record_and_secret() {
        let record = make_api_key(false, None);
        let secret = "sp-live-aabbcc.supersecretvalue".to_string();
        let new_key = NewApiKey {
            record: record.clone(),
            secret: secret.clone(),
        };
        assert_eq!(new_key.secret, secret);
        assert_eq!(new_key.record.name, record.name);
    }
}

mod interactive_host_tests {
    use systemprompt_users::ApiKeyKind;

    use super::*;

    #[test]
    fn only_a_purposeless_device_key_is_the_interactive_host() {
        let mut key = make_api_key(false, None);
        assert!(!key.is_interactive_host(), "a user-created key");
        key.kind = ApiKeyKind::Device;
        assert!(key.is_interactive_host(), "a device enrolment's key");
        key.purpose = Some("farm:run-1".to_owned());
        assert!(
            !key.is_interactive_host(),
            "a device key bound to a purpose"
        );
    }

    #[test]
    fn an_unknown_stored_kind_is_refused() {
        for kind in [ApiKeyKind::User, ApiKeyKind::Device] {
            let json = serde_json::to_string(&kind).expect("serialize");
            assert_eq!(json, format!("\"{}\"", kind.as_str()));
            let decoded: ApiKeyKind = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(decoded, kind);
        }
        assert!(serde_json::from_str::<ApiKeyKind>("\"robot\"").is_err());
    }
}
