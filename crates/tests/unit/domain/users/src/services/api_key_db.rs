//! DB-backed tests for `ApiKeyService` issuance, verification, and revocation.

use chrono::{Duration, Utc};
use std::sync::Arc;
use systemprompt_identifiers::{SessionId, UserId};
use systemprompt_models::auth::API_KEY_PREFIX;
use systemprompt_test_fixtures::{
    ensure_test_bootstrap, seed_user_row, seed_user_row_with_roles, seed_user_session, test_db_pool,
};
use systemprompt_users::{
    ApiKeyService, IssueApiKeyParams, SessionRepository, UserError, UserRepository,
};
use uuid::Uuid;

struct Ctx {
    service: ApiKeyService,
    repo: UserRepository,
    user_id: UserId,
}

async fn setup(prefix: &str) -> Ctx {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let user_id = UserId::new(Uuid::new_v4().to_string());
    let email = format!("{prefix}-{}@key.invalid", Uuid::new_v4().simple());
    seed_user_row(&pool, &user_id, &email).await.expect("user");
    Ctx {
        service: ApiKeyService::new(
            Arc::new(UserRepository::new(&pool)),
            systemprompt_users::ApiKeyLifetime::unbounded(),
        ),
        repo: UserRepository::new(&pool),
        user_id,
    }
}

#[tokio::test]
async fn issue_then_verify_round_trip_touches_usage() {
    let ctx = setup("issue").await;
    let minted = ctx
        .service
        .issue(IssueApiKeyParams {
            user_id: &ctx.user_id,
            name: "  primary  ",
            expires_at: None,
            limits: &systemprompt_users::ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: systemprompt_users::ApiKeyKind::User,
        })
        .await
        .expect("issue");

    assert!(minted.secret.starts_with(API_KEY_PREFIX));
    assert_eq!(minted.record.name, "primary");
    assert!(minted.record.last_used_at.is_none());

    let verified = ctx
        .service
        .verify(&minted.secret)
        .await
        .expect("verify")
        .expect("record");
    assert_eq!(verified.id, minted.record.id);
    assert_eq!(verified.user_id, ctx.user_id);

    let listed = ctx.service.list_for_user(&ctx.user_id).await.expect("list");
    assert_eq!(listed.len(), 1);
    assert!(
        listed[0].last_used_at.is_some(),
        "successful verify must record key usage"
    );
}

#[tokio::test]
async fn issue_rejects_blank_name() {
    let ctx = setup("blank").await;
    let result = ctx
        .service
        .issue(IssueApiKeyParams {
            user_id: &ctx.user_id,
            name: "   ",
            expires_at: None,
            limits: &systemprompt_users::ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: systemprompt_users::ApiKeyKind::User,
        })
        .await;
    assert!(matches!(result, Err(UserError::Validation(_))));
}

#[tokio::test]
async fn verify_rejects_malformed_and_mismatched_secrets() {
    let ctx = setup("reject").await;
    let minted = ctx
        .service
        .issue(IssueApiKeyParams {
            user_id: &ctx.user_id,
            name: "victim",
            expires_at: None,
            limits: &systemprompt_users::ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: systemprompt_users::ApiKeyKind::User,
        })
        .await
        .expect("issue");

    assert!(
        ctx.service
            .verify("not-an-api-key")
            .await
            .expect("no prefix")
            .is_none()
    );
    assert!(
        ctx.service
            .verify(&format!("{API_KEY_PREFIX}deadbeefdead.ffff"))
            .await
            .expect("unknown prefix")
            .is_none()
    );

    let (prefix, _) = minted.secret.split_once('.').expect("secret shape");
    let forged = format!("{prefix}.{}", "0".repeat(40));
    assert!(
        ctx.service
            .verify(&forged)
            .await
            .expect("wrong hash")
            .is_none()
    );
}

#[tokio::test]
async fn expired_key_fails_verification() {
    let ctx = setup("expired").await;
    let minted = ctx
        .service
        .issue(IssueApiKeyParams {
            user_id: &ctx.user_id,
            name: "short-lived",
            expires_at: Some(Utc::now() - Duration::hours(1)),
            limits: &systemprompt_users::ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: systemprompt_users::ApiKeyKind::User,
        })
        .await
        .expect("issue");

    assert!(
        ctx.service
            .verify(&minted.secret)
            .await
            .expect("verify")
            .is_none()
    );
}

#[tokio::test]
async fn only_a_live_device_key_stands() {
    let ctx = setup("stands").await;
    let limits = systemprompt_users::ApiKeyLimits::default();
    let issue = |name: &'static str, kind| {
        ctx.service.issue(IssueApiKeyParams {
            user_id: &ctx.user_id,
            name,
            expires_at: None,
            limits: &limits,
            scopes: &[],
            purpose: None,
            kind,
        })
    };
    let device = issue("linked device", systemprompt_users::ApiKeyKind::Device)
        .await
        .expect("issue device key");
    let personal = issue("personal", systemprompt_users::ApiKeyKind::User)
        .await
        .expect("issue user key");

    assert!(
        ctx.repo
            .is_device_key_active(&device.record.id, None)
            .await
            .expect("device key")
    );
    assert!(
        !ctx.repo
            .is_device_key_active(&personal.record.id, None)
            .await
            .expect("user key"),
        "a key a person minted is not a device link"
    );
    assert!(
        ctx.service
            .revoke(&device.record.id, &ctx.user_id)
            .await
            .expect("revoke")
    );
    assert!(
        !ctx.repo
            .is_device_key_active(&device.record.id, None)
            .await
            .expect("revoked device key")
    );
}

#[tokio::test]
async fn revoke_disables_key_and_is_idempotent() {
    let ctx = setup("revoke").await;
    let minted = ctx
        .service
        .issue(IssueApiKeyParams {
            user_id: &ctx.user_id,
            name: "revocable",
            expires_at: None,
            limits: &systemprompt_users::ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: systemprompt_users::ApiKeyKind::User,
        })
        .await
        .expect("issue");

    assert!(
        ctx.service
            .revoke(&minted.record.id, &ctx.user_id)
            .await
            .expect("revoke")
    );
    assert!(
        !ctx.service
            .revoke(&minted.record.id, &ctx.user_id)
            .await
            .expect("second revoke")
    );
    assert!(
        ctx.service
            .verify(&minted.secret)
            .await
            .expect("verify")
            .is_none()
    );

    let revoked_ids = ctx
        .repo
        .list_revoked_api_key_ids_for_user(&ctx.user_id)
        .await
        .expect("revoked ids");
    assert_eq!(revoked_ids, vec![minted.record.id.to_string()]);
}

#[tokio::test]
async fn revoking_a_key_revokes_its_bound_session() {
    let ctx = setup("revoke-session").await;
    let pool = test_db_pool().await;
    let minted = ctx
        .service
        .issue(IssueApiKeyParams {
            user_id: &ctx.user_id,
            name: "bridge",
            expires_at: None,
            limits: &systemprompt_users::ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: systemprompt_users::ApiKeyKind::User,
        })
        .await
        .expect("issue");
    let bound = ctx
        .service
        .own_session(&minted.record.id)
        .await
        .expect("bind");
    seed_user_session(&pool, &ctx.user_id, &bound)
        .await
        .expect("session");
    let unrelated = SessionId::new(format!("sess_{}", Uuid::new_v4()));
    seed_user_session(&pool, &ctx.user_id, &unrelated)
        .await
        .expect("unrelated session");
    let sessions = SessionRepository::new(&pool);
    assert!(
        sessions
            .find_active_by_id(&bound)
            .await
            .expect("lookup")
            .is_some()
    );

    assert!(
        ctx.service
            .revoke(&minted.record.id, &ctx.user_id)
            .await
            .expect("revoke")
    );
    assert!(
        sessions
            .find_active_by_id(&bound)
            .await
            .expect("lookup")
            .is_none(),
        "the key's bound session must end with the key"
    );
    assert!(
        sessions
            .find_active_by_id(&unrelated)
            .await
            .expect("lookup")
            .is_some(),
        "a session not bound to the key stays"
    );
}

#[tokio::test]
async fn rebinding_replaces_the_bound_session() {
    let ctx = setup("rebind").await;
    let minted = ctx
        .service
        .issue(IssueApiKeyParams {
            user_id: &ctx.user_id,
            name: "rebind",
            expires_at: None,
            limits: &systemprompt_users::ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: systemprompt_users::ApiKeyKind::User,
        })
        .await
        .expect("issue");
    let first = ctx
        .service
        .own_session(&minted.record.id)
        .await
        .expect("bind");
    let fresh = ctx
        .service
        .rebind_session(&minted.record.id)
        .await
        .expect("rebind");
    assert_ne!(first, fresh);
    assert_eq!(
        ctx.service
            .own_session(&minted.record.id)
            .await
            .expect("bound"),
        fresh
    );
}

#[tokio::test]
async fn an_anonymous_owner_is_refused_a_key() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let user_id = UserId::new(Uuid::new_v4().to_string());
    let email = format!("anon-{}@key.invalid", Uuid::new_v4().simple());
    seed_user_row_with_roles(&pool, &user_id, &email, &["anonymous".to_owned()])
        .await
        .expect("anonymous user");
    let service = ApiKeyService::new(
        Arc::new(UserRepository::new(&pool)),
        systemprompt_users::ApiKeyLifetime::unbounded(),
    );
    let result = service
        .issue(IssueApiKeyParams {
            user_id: &user_id,
            name: "anon",
            expires_at: None,
            limits: &systemprompt_users::ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: systemprompt_users::ApiKeyKind::Device,
        })
        .await;
    assert!(
        matches!(result, Err(UserError::AnonymousKeyOwner(ref id)) if *id == user_id),
        "{result:?}"
    );
    assert!(
        service
            .list_for_user(&user_id)
            .await
            .expect("list")
            .is_empty()
    );
}

async fn issue_key(ctx: &Ctx, name: &str) -> systemprompt_users::NewApiKey {
    ctx.service
        .issue(IssueApiKeyParams {
            user_id: &ctx.user_id,
            name,
            expires_at: None,
            limits: &systemprompt_users::ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: systemprompt_users::ApiKeyKind::User,
        })
        .await
        .expect("issue")
}

async fn assert_bind_refused(
    ctx: &Ctx,
    pool: &systemprompt_database::DbPool,
    key_id: &systemprompt_identifiers::ApiKeyId,
) {
    let sessions = SessionRepository::new(pool);
    let created = SessionId::new(format!("sess_{}", Uuid::new_v4()));
    seed_user_session(pool, &ctx.user_id, &created)
        .await
        .expect("session");
    let refused = ctx.service.confirm_session(key_id, &created).await;
    assert!(
        matches!(refused, Err(UserError::ApiKeyNotLive(ref id)) if id == key_id),
        "{refused:?}"
    );
    assert!(
        sessions
            .find_active_by_id(&created)
            .await
            .expect("lookup")
            .is_none(),
        "a session created for a refused bind must not stay live"
    );
    let rebound = ctx.service.rebind_session(key_id).await;
    assert!(
        matches!(rebound, Err(UserError::ApiKeyNotLive(_))),
        "{rebound:?}"
    );
    assert_ne!(
        ctx.repo.find_api_key_session(key_id).await.expect("bound"),
        Some(created),
        "a refused bind writes no binding"
    );
}

#[tokio::test]
async fn binding_a_session_to_a_revoked_key_is_refused() {
    let ctx = setup("bind-revoked").await;
    let pool = test_db_pool().await;
    let minted = issue_key(&ctx, "bind-revoked").await;
    assert!(
        ctx.service
            .revoke(&minted.record.id, &ctx.user_id)
            .await
            .expect("revoke")
    );
    assert_bind_refused(&ctx, &pool, &minted.record.id).await;
}

#[tokio::test]
async fn binding_a_session_to_an_expired_key_is_refused() {
    let ctx = setup("bind-expired").await;
    let pool = test_db_pool().await;
    let minted = ctx
        .service
        .issue(IssueApiKeyParams {
            user_id: &ctx.user_id,
            name: "bind-expired",
            expires_at: Some(Utc::now() - Duration::hours(1)),
            limits: &systemprompt_users::ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: systemprompt_users::ApiKeyKind::User,
        })
        .await
        .expect("issue");
    assert_bind_refused(&ctx, &pool, &minted.record.id).await;
}

#[tokio::test]
async fn binding_a_session_to_a_live_key_keeps_it_live() {
    let ctx = setup("bind-live").await;
    let pool = test_db_pool().await;
    let minted = issue_key(&ctx, "bind-live").await;
    let created = SessionId::new(format!("sess_{}", Uuid::new_v4()));
    seed_user_session(&pool, &ctx.user_id, &created)
        .await
        .expect("session");
    ctx.service
        .confirm_session(&minted.record.id, &created)
        .await
        .expect("bind");
    assert_eq!(
        ctx.repo
            .find_api_key_session(&minted.record.id)
            .await
            .expect("bound"),
        Some(created.clone())
    );
    assert!(
        SessionRepository::new(&pool)
            .find_active_by_id(&created)
            .await
            .expect("lookup")
            .is_some()
    );
}
