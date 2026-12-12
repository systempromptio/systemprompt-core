//! Tests for bridge session-exchange pure helpers and data types.
//!
//! The DB-bound issue/exchange/provision entry points require a live
//! `DbPool` and `AnalyticsProvider` chain, so they live in integration
//! tests. The helpers exercised here are pure: SHA-256 hex hashing,
//! struct construction, and Debug/Clone/Serialize impls.

use std::collections::{BTreeMap, HashMap};

use systemprompt_identifiers::{ClientId, ContextId, UserId};
use systemprompt_models::auth::{AccountKind, AuthenticatedUser, Permission};
use systemprompt_models::mcp::ToolAccess;
use systemprompt_models::sessions::role_purpose;
use systemprompt_oauth::services::bridge::{
    BridgeAuthResult, BridgeExchangeCode, BridgeOAuthClient, bridge_holder, hash_exchange_code,
};

#[test]
fn hash_exchange_code_is_64_hex_chars() {
    let hash = hash_exchange_code("any-code");

    assert_eq!(hash.len(), 64);
    assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(hash.chars().all(|c| !c.is_ascii_uppercase()));
}

#[test]
fn hash_exchange_code_is_deterministic() {
    let a = hash_exchange_code("repeatable-input");
    let b = hash_exchange_code("repeatable-input");

    assert_eq!(a, b);
}

#[test]
fn hash_exchange_code_differs_per_input() {
    let a = hash_exchange_code("alpha");
    let b = hash_exchange_code("beta");

    assert_ne!(a, b);
}

#[test]
fn hash_exchange_code_handles_empty_input() {
    // SHA-256 of the empty string is a well-known constant; we only assert
    // the function does not panic and returns the canonical length.
    let hash = hash_exchange_code("");

    assert_eq!(hash.len(), 64);
    assert_eq!(
        hash,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn hash_exchange_code_handles_long_input() {
    let long = "x".repeat(4096);
    let hash = hash_exchange_code(&long);

    assert_eq!(hash.len(), 64);
}

#[test]
fn bridge_auth_result_round_trips_through_serde() {
    let mut headers = HashMap::new();
    headers.insert("x-user-id".to_string(), "user_1".to_string());

    let result = BridgeAuthResult {
        token: "jwt.token.value".to_string(),
        ttl: 3600,
        headers,
        device_token: None,
    };

    let json = serde_json::to_string(&result).expect("serialize bridge auth result");

    assert!(json.contains("\"token\":\"jwt.token.value\""));
    assert!(json.contains("\"ttl\":3600"));
    assert!(json.contains("\"x-user-id\""));
}

#[test]
fn bridge_auth_result_clone_preserves_fields() {
    let mut headers = HashMap::new();
    headers.insert("k".to_string(), "v".to_string());

    let original = BridgeAuthResult {
        token: "tok".to_string(),
        ttl: 60,
        headers,
        device_token: None,
    };
    let cloned = original.clone();

    assert_eq!(cloned.token, original.token);
    assert_eq!(cloned.ttl, original.ttl);
    assert_eq!(cloned.headers, original.headers);
}

#[test]
fn bridge_exchange_code_serialises_iso_timestamp() {
    let issued = BridgeExchangeCode {
        code: "code-value".to_string(),
        expires_at: chrono::DateTime::from_timestamp(1_700_000_000, 0).expect("valid timestamp"),
    };

    let json = serde_json::to_string(&issued).expect("serialize exchange code");

    assert!(json.contains("\"code\":\"code-value\""));
    assert!(json.contains("2023"));
}

#[test]
fn bridge_oauth_client_serialises_secret() {
    let client = BridgeOAuthClient {
        client_id: ClientId::new("bridge:user_42"),
        client_secret: "secret_xyz".to_string(),
        scopes: vec!["hook:govern".to_string(), "hook:track".to_string()],
        token_endpoint: "https://example.test/oauth/token".to_string(),
    };

    let json = serde_json::to_string(&client).expect("serialize bridge oauth client");

    assert!(json.contains("\"client_id\":\"bridge:user_42\""));
    assert!(json.contains("\"client_secret\":\"secret_xyz\""));
    assert!(json.contains("hook:govern"));
    assert!(json.contains("https://example.test/oauth/token"));
}

// The property the CLI-side suite cannot prove: what lands in the database is
// the hash, not the code. A device-link code and its sha256 are both 64 hex
// characters, so any assertion about the stored value's *shape* passes
// whichever is written. Only the issuing call has both, so only here can the
// two be told apart.
mod stored_form {
    use super::hash_exchange_code;
    use std::sync::Arc;

    use systemprompt_identifiers::UserId;
    use systemprompt_oauth::services::issue_bridge_exchange_code;
    use systemprompt_test_fixtures::{ensure_test_bootstrap, seed_user_row, test_db_pool};
    use systemprompt_users::{UserRepository, UserService};
    use uuid::Uuid;

    // Why: a copy of this table must not yield a working code. Storing the
    // plaintext would be invisible to every shape-based check.
    #[tokio::test]
    async fn the_row_holds_the_hash_of_the_issued_code_and_never_the_code() {
        ensure_test_bootstrap();
        let pool = test_db_pool().await;
        let repo = systemprompt_test_fixtures::oauth_fixture_repository(&pool);

        let id = format!("bridgehash-{}", Uuid::new_v4().simple());
        let user = UserId::new(&id);
        seed_user_row(&pool, &user, &format!("{id}@bridgehash.invalid"))
            .await
            .expect("seed user");

        let users = UserService::new(Arc::new(UserRepository::new(&pool)));
        let issued = issue_bridge_exchange_code(&repo, &users, &user)
            .await
            .expect("issue exchange code");

        // `consume` looks a code up by its hash, so it is the discriminator:
        // if the plaintext were the stored key, the hash would find nothing
        // and the plaintext would find the user. Checked in that order because
        // consuming is destructive.
        assert!(
            repo.consume_bridge_exchange_code(&issued.code)
                .await
                .expect("lookup by plaintext")
                .is_none(),
            "the plaintext code must not be a key into this table"
        );

        assert_eq!(
            repo.consume_bridge_exchange_code(&hash_exchange_code(&issued.code))
                .await
                .expect("lookup by hash"),
            Some(user),
            "the hash of the issued code must be what the row is keyed on"
        );
    }
}

fn admin_owner() -> AuthenticatedUser {
    AuthenticatedUser {
        id: UserId::new("owner-admin"),
        username: "owner".to_owned(),
        email: "owner@example.com".to_owned(),
        permissions: vec![Permission::Admin, Permission::User],
        roles: vec!["admin".to_owned(), "crm".to_owned()],
        attributes: BTreeMap::from([("team".to_owned(), serde_json::json!("sales"))]),
        account_kind: AccountKind::Person,
    }
}

#[test]
fn a_remote_role_token_holds_the_owner_without_administrative_reach() {
    let purpose = role_purpose(&ContextId::generate());
    let owner = admin_owner();

    let holder = bridge_holder(&owner, Some(&purpose));

    assert_eq!(
        holder.permissions,
        vec![Permission::AdminMember, Permission::User]
    );
    assert!(!holder.is_admin());
    assert!(!holder.roles.iter().any(|role| role == "admin"));
    assert!(holder.roles.iter().any(|role| role == "user"));
    assert!(holder.roles.iter().any(|role| role == "crm"));
    assert_eq!(holder.attributes, owner.attributes);
    assert_eq!(holder.id, owner.id);
}

#[test]
fn a_remote_role_token_is_refused_an_admin_gated_tool_and_an_admin_scoped_server() {
    let purpose = role_purpose(&ContextId::generate());
    let holder = bridge_holder(&admin_owner(), Some(&purpose));
    let by_role = ToolAccess {
        scopes: Vec::new(),
        roles: vec!["admin".to_owned()],
        groups: Vec::new(),
    };
    let scoped = ToolAccess {
        scopes: vec![Permission::Admin],
        roles: Vec::new(),
        groups: Vec::new(),
    };
    let user_tool = ToolAccess {
        scopes: vec![Permission::User],
        roles: Vec::new(),
        groups: Vec::new(),
    };

    assert!(!by_role.permits(Some(&holder), &[]));
    assert!(!scoped.permits(Some(&holder), &[]));
    assert!(user_tool.permits(Some(&holder), &[]));
    assert!(
        !holder
            .permissions
            .iter()
            .any(|held| held.grants(&Permission::Admin)),
        "a server declaring the admin scope refuses the role"
    );
    assert!(by_role.permits(Some(&admin_owner()), &[]));
}

#[test]
fn a_remote_role_token_of_a_non_admin_owner_carries_neither_admin_scope() {
    let purpose = role_purpose(&ContextId::generate());
    let owner = AuthenticatedUser {
        permissions: vec![Permission::User],
        roles: vec!["user".to_owned()],
        ..admin_owner()
    };

    let holder = bridge_holder(&owner, Some(&purpose));

    assert_eq!(holder.permissions, vec![Permission::User]);
    assert!(!holder.permissions.contains(&Permission::AdminMember));
    assert!(!holder.is_admin());
}

#[test]
fn a_remote_role_token_of_an_admin_owner_reaches_only_declared_member_admin_tools() {
    let purpose = role_purpose(&ContextId::generate());
    let holder = bridge_holder(&admin_owner(), Some(&purpose));
    let declared = ToolAccess {
        scopes: vec![Permission::AdminMember],
        roles: Vec::new(),
        groups: Vec::new(),
    };
    let undeclared = ToolAccess {
        scopes: vec![Permission::Admin],
        roles: Vec::new(),
        groups: Vec::new(),
    };

    assert!(declared.permits(Some(&holder), &[]));
    assert!(!undeclared.permits(Some(&holder), &[]));
    assert!(declared.permits(Some(&admin_owner()), &[]));
    assert!(undeclared.permits(Some(&admin_owner()), &[]));
}

#[test]
fn a_token_with_no_role_purpose_keeps_the_owner_as_loaded() {
    let owner = admin_owner();

    for purpose in [None, Some("device-link"), Some("farm:run-1")] {
        let holder = bridge_holder(&owner, purpose);
        assert_eq!(holder.permissions, owner.permissions);
        assert_eq!(holder.roles, owner.roles);
    }
}
