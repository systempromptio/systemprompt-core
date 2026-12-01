//! The caller purpose an administrator may bind to an issued key: only one
//! the operator's allowlist admits, only on a service account's key, and only
//! with a known issuer, who is recorded on the key.

use std::sync::Arc;
use systemprompt_identifiers::UserId;
use systemprompt_models::auth::IssuablePurposes;
use systemprompt_test_fixtures::{ensure_test_bootstrap, seed_user_row, test_db_pool};
use systemprompt_users::{
    AdminIssuance, ApiKeyKind, ApiKeyLifetime, ApiKeyLimits, ApiKeyService, EnsuredApiKey,
    IssueApiKeyParams, NewApiKey, NewServiceAccount, UserError, UserRepository,
};
use uuid::Uuid;

struct Ctx {
    service: ApiKeyService,
    repo: UserRepository,
    admin: UserId,
    person: UserId,
    issuable: IssuablePurposes,
}

async fn setup() -> Ctx {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let admin = UserId::new(Uuid::new_v4().to_string());
    let person = UserId::new(Uuid::new_v4().to_string());
    for user in [&admin, &person] {
        let email = format!("purpose-{}@key.invalid", Uuid::new_v4().simple());
        seed_user_row(&pool, user, &email).await.expect("user");
    }
    Ctx {
        service: ApiKeyService::new(
            Arc::new(UserRepository::new(&pool)),
            ApiKeyLifetime::unbounded(),
        ),
        repo: UserRepository::new(&pool),
        admin,
        person,
        issuable: IssuablePurposes::from_patterns(&["farm:*", "workflow:*:write"])
            .expect("patterns"),
    }
}

async fn service_account(ctx: &Ctx) -> UserId {
    ctx.repo
        .ensure_service_account(NewServiceAccount {
            name: format!("purpose-bot-{}", Uuid::new_v4().simple()),
            email: format!("svc-{}@svc.invalid", Uuid::new_v4().simple()),
            created_by: ctx.admin.clone(),
        })
        .await
        .expect("service account")
        .user
        .id
}

async fn issue(
    ctx: &Ctx,
    target: &UserId,
    purpose: Option<&str>,
    issuable: &IssuablePurposes,
    issued_by: Option<&UserId>,
) -> Result<NewApiKey, UserError> {
    ctx.service
        .issue_for_admin(
            IssueApiKeyParams {
                user_id: target,
                name: "farm",
                expires_at: None,
                limits: &ApiKeyLimits::default(),
                scopes: &[],
                purpose: None,
                kind: ApiKeyKind::User,
            },
            AdminIssuance {
                issued_by,
                purpose,
                issuable,
            },
        )
        .await
}

async fn key_count(ctx: &Ctx, user: &UserId) -> usize {
    ctx.service.list_for_user(user).await.expect("list").len()
}

#[tokio::test]
async fn admin_purpose_on_a_service_account_is_bound_and_the_issuer_recorded() {
    let ctx = setup().await;
    let account = service_account(&ctx).await;
    for purpose in ["farm:tenant-a", "workflow:def-1:write"] {
        let issued = issue(
            &ctx,
            &account,
            Some(purpose),
            &ctx.issuable,
            Some(&ctx.admin),
        )
        .await
        .expect("an allowlisted purpose on a service account");
        assert_eq!(issued.record.purpose.as_deref(), Some(purpose));
        assert_eq!(issued.record.issued_by.as_ref(), Some(&ctx.admin));
    }
    let stored = ctx.service.list_for_user(&account).await.expect("list");
    assert!(
        stored
            .iter()
            .all(|key| key.issued_by.as_ref() == Some(&ctx.admin)),
        "the issuer is read back from the row: {stored:?}"
    );
}

#[tokio::test]
async fn admin_purpose_is_refused_when_the_allowlist_is_empty() {
    let ctx = setup().await;
    let account = service_account(&ctx).await;
    let result = issue(
        &ctx,
        &account,
        Some("farm:tenant-a"),
        &IssuablePurposes::default(),
        Some(&ctx.admin),
    )
    .await;
    assert!(
        matches!(result, Err(UserError::Validation(_))),
        "an empty allowlist admits nothing, got {result:?}"
    );
    assert_eq!(key_count(&ctx, &account).await, 0, "no key is created");
}

#[tokio::test]
async fn admin_purpose_outside_the_allowlist_is_refused_and_leaves_no_key() {
    let ctx = setup().await;
    let account = service_account(&ctx).await;
    for purpose in [
        "document_download:doc-1@3",
        "document_upload:up-1",
        "workflow:def-1",
        "workflow:def-1:read",
        "workflow::write",
        "farm:",
        "farm",
        "farm:a:b",
        "FARM:tenant-a",
        " farm:tenant-a",
        "farm:tenant\n-a",
        "",
    ] {
        let result = issue(
            &ctx,
            &account,
            Some(purpose),
            &ctx.issuable,
            Some(&ctx.admin),
        )
        .await;
        assert!(
            matches!(result, Err(UserError::Validation(_))),
            "{purpose:?} must be refused, got {result:?}"
        );
    }
    assert_eq!(key_count(&ctx, &account).await, 0, "no key is created");
}

#[tokio::test]
async fn admin_purpose_on_a_person_is_refused_and_leaves_no_key() {
    let ctx = setup().await;
    let result = issue(
        &ctx,
        &ctx.person,
        Some("farm:tenant-a"),
        &ctx.issuable,
        Some(&ctx.admin),
    )
    .await;
    assert!(
        matches!(result, Err(UserError::Validation(_))),
        "a person's key must not carry a purpose, got {result:?}"
    );
    assert_eq!(key_count(&ctx, &ctx.person).await, 0);
}

#[tokio::test]
async fn admin_purpose_without_a_known_issuer_is_refused() {
    let ctx = setup().await;
    let account = service_account(&ctx).await;
    let result = issue(&ctx, &account, Some("farm:tenant-a"), &ctx.issuable, None).await;
    assert!(
        matches!(result, Err(UserError::Validation(_))),
        "a purpose-bound key records its issuer, got {result:?}"
    );
    assert_eq!(key_count(&ctx, &account).await, 0);
}

#[tokio::test]
async fn admin_purpose_on_a_missing_target_is_not_found() {
    let ctx = setup().await;
    let missing = UserId::new(Uuid::new_v4().to_string());
    let result = issue(
        &ctx,
        &missing,
        Some("farm:tenant-a"),
        &ctx.issuable,
        Some(&ctx.admin),
    )
    .await;
    assert!(
        matches!(&result, Err(UserError::NotFound(id)) if *id == missing),
        "an unknown target must be reported as not found, got {result:?}"
    );
}

#[tokio::test]
async fn admin_issuance_without_a_purpose_serves_a_person_and_records_the_issuer() {
    let ctx = setup().await;
    let account = service_account(&ctx).await;
    for target in [&ctx.person, &account] {
        let issued = issue(
            &ctx,
            target,
            None,
            &IssuablePurposes::default(),
            Some(&ctx.admin),
        )
        .await
        .expect("no purpose needs no allowlist");
        assert_eq!(issued.record.purpose, None);
        assert_eq!(issued.record.issued_by.as_ref(), Some(&ctx.admin));
    }
}

#[tokio::test]
async fn ensure_for_admin_reuses_a_key_only_of_the_same_purpose() {
    let ctx = setup().await;
    let account = service_account(&ctx).await;
    let ensure = |purpose: &'static str| {
        let ctx = &ctx;
        let account = &account;
        async move {
            ctx.service
                .ensure_for_admin(
                    IssueApiKeyParams {
                        user_id: account,
                        name: "farm",
                        expires_at: None,
                        limits: &ApiKeyLimits::default(),
                        scopes: &[],
                        purpose: None,
                        kind: ApiKeyKind::User,
                    },
                    AdminIssuance {
                        issued_by: Some(&ctx.admin),
                        purpose: Some(purpose),
                        issuable: &ctx.issuable,
                    },
                    chrono::TimeDelta::zero(),
                )
                .await
                .expect("ensure")
        }
    };

    assert!(matches!(ensure("farm:a").await, EnsuredApiKey::Issued(_)));
    assert!(matches!(ensure("farm:a").await, EnsuredApiKey::Existing(_)));
    assert!(
        matches!(ensure("farm:b").await, EnsuredApiKey::Issued(_)),
        "a key bound to another purpose never stands in"
    );
    assert_eq!(key_count(&ctx, &account).await, 2);
}

#[tokio::test]
async fn an_in_process_issuer_records_no_issuer() {
    let ctx = setup().await;
    let issued = ctx
        .service
        .issue(IssueApiKeyParams {
            user_id: &ctx.person,
            name: "run",
            expires_at: None,
            limits: &ApiKeyLimits::default(),
            scopes: &[],
            purpose: Some("farm:run-1"),
            kind: ApiKeyKind::User,
        })
        .await
        .expect("in-process issue");
    assert_eq!(issued.record.purpose.as_deref(), Some("farm:run-1"));
    assert_eq!(issued.record.issued_by, None);
}

#[tokio::test]
async fn merging_the_issuer_moves_the_keys_they_issued_to_the_surviving_account() {
    let ctx = setup().await;
    let pool = test_db_pool().await;
    let survivor = UserId::new(Uuid::new_v4().to_string());
    let email = format!("purpose-{}@key.invalid", Uuid::new_v4().simple());
    seed_user_row(&pool, &survivor, &email).await.expect("user");
    let issued = issue(
        &ctx,
        &ctx.person,
        None,
        &IssuablePurposes::default(),
        Some(&ctx.admin),
    )
    .await
    .expect("issue");

    systemprompt_test_fixtures::merging_user_service(&pool)
        .expect("user service")
        .merge_users(&ctx.admin, &survivor)
        .await
        .expect("merge");

    let stored = ctx.service.list_for_user(&ctx.person).await.expect("list");
    let key = stored
        .iter()
        .find(|key| key.id == issued.record.id)
        .expect("the key outlives its issuer's merge");
    assert_eq!(key.issued_by.as_ref(), Some(&survivor));
}
