//! Regression coverage for the gateway bootstrap deadlock: a freshly minted
//! bridge JWT must have a backing `user_sessions` row so the hardened gateway
//! validator (which requires an active session) admits it on first use, and
//! that row must carry the analytics captured from the exchange request.

use std::path::PathBuf;

use crate::{create_test_user, setup_test_db};
use http::HeaderMap;
use systemprompt_analytics::AnalyticsService;
use systemprompt_identifiers::SessionId;
use systemprompt_manifest::Config;
use systemprompt_manifest::profile::RateLimitsConfig;
use systemprompt_models::auth::JwtAudience;
use systemprompt_oauth::services::{BridgeAccessRequest, issue_bridge_access};

fn user_provider(db: &systemprompt_database::DbPool) -> systemprompt_users::UserService {
    systemprompt_users::UserService::new(std::sync::Arc::new(
        systemprompt_users::UserRepository::new(db),
    ))
}

fn test_config() -> Config {
    let database_url =
        std::env::var("DATABASE_URL").expect("DATABASE_URL environment variable required");
    Config {
        instance_id: systemprompt_identifiers::InstanceId::new("test-instance"),
        metrics_port: None,
        max_concurrent_streams: 256,
        role: Default::default(),
        advertise_url: None,
        max_in_flight: None,
        max_probe_in_flight: std::num::NonZeroU32::new(64).expect("non-zero"),
        max_route_body_bytes: 16 * 1024 * 1024,
        shutdown: Default::default(),
        sitename: "test".to_string(),
        database_type: "postgres".to_string(),
        database_url,
        database_write_url: None,
        database_session_url: None,
        github_link: String::new(),
        system_path: String::new(),
        services_path: String::new(),
        bin_path: String::new(),
        skills_path: String::new(),
        settings_path: String::new(),
        content_config_path: String::new(),
        geoip_database_path: None,
        web_path: String::new(),
        web_config_path: String::new(),
        web_metadata_path: String::new(),
        host: "127.0.0.1".to_string(),
        port: 8080,
        api_server_url: "http://127.0.0.1:8080".to_string(),
        api_internal_url: "http://127.0.0.1:8080".to_string(),
        claim_agent_runs: true,
        api_external_url: "http://127.0.0.1:8080".to_string(),
        jwt_issuer: "https://test.invalid".to_string(),
        jwt_access_token_expiration: 3600,
        jwt_refresh_token_expiration: 604_800,
        jwt_audiences: vec![JwtAudience::Bridge],
        allowed_resource_audiences: Vec::new(),
        trusted_issuers: Vec::new(),
        id_jag_ttl_secs: 300,
        signing_key_path: PathBuf::new(),
        use_https: false,
        rate_limits: RateLimitsConfig::default(),
        retention: systemprompt_manifest::profile::RetentionConfig::default(),
        planes: Default::default(),
        cors_allowed_origins: Vec::new(),
        trusted_proxies: Vec::new(),
        is_cloud: false,
        content_negotiation: Default::default(),
        security_headers: Default::default(),
        allow_registration: false,
        allow_dynamic_client_registration: true,
        api_key_max_lifetime_days: None,
        api_key_issuable_purposes: Default::default(),
        login_page_url: None,
        ui_session: Default::default(),
        authorize: Default::default(),
        restricted_roles: Default::default(),
        anonymous_access: Default::default(),
        system_admin_username: "admin".to_string(),
        system_admin_email: None,
    }
}

fn exchange_request_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", "203.0.113.7".parse().unwrap());
    headers.insert("user-agent", "test-agent/1.0".parse().unwrap());
    headers
}

fn exchange_headers_with_session(session_id: &SessionId) -> HeaderMap {
    let mut headers = exchange_request_headers();
    headers.insert(
        systemprompt_identifiers::headers::SESSION_ID,
        session_id.as_str().parse().unwrap(),
    );
    headers
}

#[tokio::test]
async fn fresh_bridge_jwt_has_active_session_for_profile_discovery() {
    let config = test_config();
    let db = setup_test_db().await;
    let user_id = create_test_user(&db).await;
    let analytics = AnalyticsService::new(
        None,
        None,
        &systemprompt_test_fixtures::fixture_analytics_repositories(&db).expect("repositories"),
    );

    let result = issue_bridge_access(
        &systemprompt_test_fixtures::test_signing_keys(),
        &analytics,
        &*systemprompt_test_fixtures::fixture_session_store(&db),
        &user_provider(&db),
        BridgeAccessRequest::bridge(
            &config.jwt_issuer,
            &exchange_request_headers(),
            None,
            &user_id,
        ),
    )
    .await
    .expect("mint bridge access");
    assert!(
        result.device_token.is_some(),
        "a bridge client's own exchange carries the private device token"
    );
    assert_ne!(result.device_token.as_deref(), Some(result.token.as_str()));

    let session_id = SessionId::new(
        result
            .headers
            .get(systemprompt_identifiers::headers::SESSION_ID)
            .expect("minted token carries a session id"),
    );

    let session = systemprompt_test_fixtures::fixture_session_store(&db)
        .find_active_by_id(&session_id)
        .await
        .expect("session lookup ok")
        .expect("freshly minted bridge JWT must have an active session row");

    assert_eq!(
        session.user_id.as_ref().map(|u| u.as_str()),
        Some(user_id.as_str()),
        "session must be bound to the minting user"
    );
}

#[tokio::test]
async fn bridge_session_captures_request_analytics() {
    let config = test_config();
    let db = setup_test_db().await;
    let user_id = create_test_user(&db).await;
    let analytics = AnalyticsService::new(
        None,
        None,
        &systemprompt_test_fixtures::fixture_analytics_repositories(&db).expect("repositories"),
    );

    let caller_ip = "203.0.113.7".parse().ok();
    let result = issue_bridge_access(
        &systemprompt_test_fixtures::test_signing_keys(),
        &analytics,
        &*systemprompt_test_fixtures::fixture_session_store(&db),
        &user_provider(&db),
        BridgeAccessRequest::bridge(
            &config.jwt_issuer,
            &exchange_request_headers(),
            caller_ip,
            &user_id,
        ),
    )
    .await
    .expect("mint bridge access");

    let session_id = result
        .headers
        .get(systemprompt_identifiers::headers::SESSION_ID)
        .expect("minted token carries a session id");

    let pool = db.pool();
    let row = sqlx::query!(
        "SELECT ip_address, user_agent FROM user_sessions WHERE session_id = $1",
        session_id
    )
    .fetch_one(pool.as_ref())
    .await
    .expect("session row exists");

    assert_eq!(
        row.ip_address.as_deref(),
        Some("203.0.113.7"),
        "session row must record the exchanging device IP"
    );
    assert_eq!(
        row.user_agent.as_deref(),
        Some("test-agent/1.0"),
        "session row must record the exchanging device user-agent"
    );
}

#[tokio::test]
async fn bridge_jwt_binds_supplied_session_id() {
    let config = test_config();
    let db = setup_test_db().await;
    let user_id = create_test_user(&db).await;
    let analytics = AnalyticsService::new(
        None,
        None,
        &systemprompt_test_fixtures::fixture_analytics_repositories(&db).expect("repositories"),
    );

    let supplied = SessionId::generate();
    let result = issue_bridge_access(
        &systemprompt_test_fixtures::test_signing_keys(),
        &analytics,
        &*systemprompt_test_fixtures::fixture_session_store(&db),
        &user_provider(&db),
        BridgeAccessRequest::bridge(
            &config.jwt_issuer,
            &exchange_headers_with_session(&supplied),
            None,
            &user_id,
        ),
    )
    .await
    .expect("mint bridge access");

    assert_eq!(
        result
            .headers
            .get(systemprompt_identifiers::headers::SESSION_ID)
            .map(String::as_str),
        Some(supplied.as_str()),
        "minted JWT must carry the session id the bridge supplied via x-session-id"
    );

    let session = systemprompt_test_fixtures::fixture_session_store(&db)
        .find_active_by_id(&supplied)
        .await
        .expect("session lookup ok")
        .expect("supplied session id must back an active row");
    assert_eq!(
        session.user_id.as_ref().map(|u| u.as_str()),
        Some(user_id.as_str())
    );
}

#[tokio::test]
async fn repeated_mint_with_same_session_id_is_idempotent() {
    let config = test_config();
    let db = setup_test_db().await;
    let user_id = create_test_user(&db).await;
    let analytics = AnalyticsService::new(
        None,
        None,
        &systemprompt_test_fixtures::fixture_analytics_repositories(&db).expect("repositories"),
    );

    let supplied = SessionId::generate();
    let headers = exchange_headers_with_session(&supplied);

    // The bridge re-mints hourly with its stable session id; both mints must
    // succeed (idempotent upsert), not fail on the existing primary key.
    issue_bridge_access(
        &systemprompt_test_fixtures::test_signing_keys(),
        &analytics,
        &*systemprompt_test_fixtures::fixture_session_store(&db),
        &user_provider(&db),
        BridgeAccessRequest::bridge(&config.jwt_issuer, &headers, None, &user_id),
    )
    .await
    .expect("first mint");
    issue_bridge_access(
        &systemprompt_test_fixtures::test_signing_keys(),
        &analytics,
        &*systemprompt_test_fixtures::fixture_session_store(&db),
        &user_provider(&db),
        BridgeAccessRequest::bridge(&config.jwt_issuer, &headers, None, &user_id),
    )
    .await
    .expect("re-mint with the same session id must not fail");

    let pool = db.pool();
    let count = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM user_sessions WHERE session_id = $1",
        supplied.as_str()
    )
    .fetch_one(pool.as_ref())
    .await
    .expect("count query");
    assert_eq!(count, Some(1), "re-mint must reuse the single session row");
}

#[tokio::test]
async fn a_purposed_exchange_gets_no_device_token() {
    let config = test_config();
    let db = setup_test_db().await;
    let user_id = create_test_user(&db).await;
    let analytics = AnalyticsService::new(
        None,
        None,
        &systemprompt_test_fixtures::fixture_analytics_repositories(&db).expect("repositories"),
    );
    let result = issue_bridge_access(
        &systemprompt_test_fixtures::test_signing_keys(),
        &analytics,
        &*systemprompt_test_fixtures::fixture_session_store(&db),
        &user_provider(&db),
        BridgeAccessRequest::bridge(
            &config.jwt_issuer,
            &exchange_request_headers(),
            None,
            &user_id,
        )
        .with_purpose(Some("farm:run-1".to_owned())),
    )
    .await
    .expect("mint bridge access");
    assert!(result.device_token.is_none());
}
