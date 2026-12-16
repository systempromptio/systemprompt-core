//! DB-backed tests for an administrator's API-key issuance: the purpose a key
//! may carry, the account it may be bound to, and the issuer it records.

use std::sync::Arc;

use chrono::TimeDelta;
use systemprompt_identifiers::UserId;
use systemprompt_models::auth::IssuablePurposes;
use systemprompt_test_fixtures::{ensure_test_bootstrap, seed_user_row, test_db_pool};
use systemprompt_users::{
    AdminIssuance, ApiKeyKind, ApiKeyLifetime, ApiKeyLimits, ApiKeyService, EnsuredApiKey,
    IssueApiKeyParams, NewServiceAccount, UserError, UserRepository,
};
use uuid::Uuid;

struct Ctx {
    service: ApiKeyService,
    repo: Arc<UserRepository>,
    admin: UserId,
    robot: UserId,
    human: UserId,
    issuable: IssuablePurposes,
}

async fn setup() -> Ctx {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = Arc::new(UserRepository::new(&pool));
    let tag = Uuid::new_v4().simple().to_string();
    let admin = UserId::new(format!("issuer-{tag}"));
    seed_user_row(&pool, &admin, &format!("issuer-{tag}@example.invalid"))
        .await
        .expect("seed issuer");
    let human = UserId::new(format!("person-{tag}"));
    seed_user_row(&pool, &human, &format!("person-{tag}@example.invalid"))
        .await
        .expect("seed person");
    let robot = repo
        .ensure_service_account(NewServiceAccount {
            name: format!("harvester-{tag}"),
            email: format!("harvester-{tag}@example.invalid"),
            created_by: admin.clone(),
        })
        .await
        .expect("service account")
        .user
        .id;
    Ctx {
        service: ApiKeyService::new(Arc::clone(&repo), ApiKeyLifetime::unbounded()),
        repo,
        admin,
        robot,
        human,
        issuable: IssuablePurposes::from_patterns(&["farm:*", "workflow:*:write"])
            .expect("patterns"),
    }
}

fn params<'a>(user_id: &'a UserId, limits: &'a ApiKeyLimits) -> IssueApiKeyParams<'a> {
    IssueApiKeyParams {
        user_id,
        name: "broker",
        expires_at: None,
        limits,
        scopes: &[],
        purpose: None,
        kind: ApiKeyKind::User,
    }
}

impl Ctx {
    fn admin<'a>(&'a self, purpose: Option<&'a str>) -> AdminIssuance<'a> {
        AdminIssuance {
            issued_by: Some(&self.admin),
            purpose,
            issuable: &self.issuable,
        }
    }

    async fn key_count(&self, user: &UserId) -> usize {
        self.repo
            .list_api_keys_for_user(user)
            .await
            .expect("list keys")
            .len()
    }
}

fn assert_validation(result: Result<impl std::fmt::Debug, UserError>, needle: &str) {
    match result {
        Err(UserError::Validation(message)) => {
            assert!(message.contains(needle), "{message}");
        },
        other => panic!("expected a validation refusal naming {needle:?}, got {other:?}"),
    }
}

#[tokio::test]
async fn a_listed_purpose_is_bound_to_a_service_accounts_key_with_its_issuer() {
    let ctx = setup().await;
    let limits = ApiKeyLimits::default();

    let issued = ctx
        .service
        .issue_for_admin(params(&ctx.robot, &limits), ctx.admin(Some("farm:north")))
        .await
        .expect("listed purpose");

    assert_eq!(issued.record.purpose.as_deref(), Some("farm:north"));
    assert_eq!(issued.record.issued_by.as_ref(), Some(&ctx.admin));
    let stored = ctx
        .repo
        .list_api_keys_for_user(&ctx.robot)
        .await
        .expect("list");
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].purpose.as_deref(), Some("farm:north"));
    assert_eq!(stored[0].issued_by.as_ref(), Some(&ctx.admin));
}

#[tokio::test]
async fn a_wildcard_stands_for_exactly_one_segment() {
    let ctx = setup().await;
    let limits = ApiKeyLimits::default();

    let middle = ctx
        .service
        .issue_for_admin(
            params(&ctx.robot, &limits),
            ctx.admin(Some("workflow:w7:write")),
        )
        .await
        .expect("one segment in the middle");
    assert_eq!(middle.record.purpose.as_deref(), Some("workflow:w7:write"));

    for refused in [
        "farm:north:east",
        "farm",
        "workflow:w7:read",
        "workflow:a:b:write",
    ] {
        assert_validation(
            ctx.service
                .issue_for_admin(params(&ctx.robot, &limits), ctx.admin(Some(refused)))
                .await,
            "issuable_purposes",
        );
    }
    assert_eq!(
        ctx.key_count(&ctx.robot).await,
        1,
        "no refusal created a key"
    );
}

#[tokio::test]
async fn an_unlisted_purpose_is_refused_and_creates_no_key() {
    let ctx = setup().await;
    let limits = ApiKeyLimits::default();

    assert_validation(
        ctx.service
            .issue_for_admin(params(&ctx.robot, &limits), ctx.admin(Some("orchard:1")))
            .await,
        "issuable_purposes",
    );
    assert_eq!(ctx.key_count(&ctx.robot).await, 0);
}

#[tokio::test]
async fn the_empty_default_list_admits_no_purpose() {
    let ctx = setup().await;
    let limits = ApiKeyLimits::default();
    let none = IssuablePurposes::default();

    assert_validation(
        ctx.service
            .issue_for_admin(
                params(&ctx.robot, &limits),
                AdminIssuance {
                    issued_by: Some(&ctx.admin),
                    purpose: Some("farm:north"),
                    issuable: &none,
                },
            )
            .await,
        "issuable_purposes",
    );
    assert_eq!(ctx.key_count(&ctx.robot).await, 0);
}

#[tokio::test]
async fn a_purpose_is_refused_for_a_human_account() {
    let ctx = setup().await;
    let limits = ApiKeyLimits::default();

    assert_validation(
        ctx.service
            .issue_for_admin(params(&ctx.human, &limits), ctx.admin(Some("farm:north")))
            .await,
        "service account",
    );
    assert_eq!(ctx.key_count(&ctx.human).await, 0);
}

#[tokio::test]
async fn a_purpose_is_refused_when_the_issuer_is_unknown() {
    let ctx = setup().await;
    let limits = ApiKeyLimits::default();

    assert_validation(
        ctx.service
            .issue_for_admin(
                params(&ctx.robot, &limits),
                AdminIssuance {
                    issued_by: None,
                    purpose: Some("farm:north"),
                    issuable: &ctx.issuable,
                },
            )
            .await,
        "issuer",
    );
    assert_eq!(ctx.key_count(&ctx.robot).await, 0);
}

#[tokio::test]
async fn a_key_without_a_purpose_still_records_its_issuer() {
    let ctx = setup().await;
    let limits = ApiKeyLimits::default();

    let issued = ctx
        .service
        .issue_for_admin(params(&ctx.human, &limits), ctx.admin(None))
        .await
        .expect("plain key");

    assert!(issued.record.purpose.is_none());
    assert_eq!(issued.record.issued_by.as_ref(), Some(&ctx.admin));
}

#[tokio::test]
async fn ensure_reuses_a_key_only_when_it_is_bound_to_the_same_purpose() {
    let ctx = setup().await;
    let limits = ApiKeyLimits::default();
    let renew = TimeDelta::zero();

    let first = ctx
        .service
        .ensure_for_admin(
            params(&ctx.robot, &limits),
            ctx.admin(Some("farm:north")),
            renew,
        )
        .await
        .expect("first");
    let EnsuredApiKey::Issued(first) = first else {
        panic!("a fresh account has no key to reuse");
    };

    let same = ctx
        .service
        .ensure_for_admin(
            params(&ctx.robot, &limits),
            ctx.admin(Some("farm:north")),
            renew,
        )
        .await
        .expect("same purpose");
    match same {
        EnsuredApiKey::Existing(key) => assert_eq!(key.id, first.record.id),
        EnsuredApiKey::Issued(_) => panic!("the same purpose reuses the live key"),
    }

    let other = ctx
        .service
        .ensure_for_admin(
            params(&ctx.robot, &limits),
            ctx.admin(Some("farm:south")),
            renew,
        )
        .await
        .expect("other purpose");
    match other {
        EnsuredApiKey::Issued(key) => {
            assert_ne!(key.record.id, first.record.id);
            assert_eq!(key.record.purpose.as_deref(), Some("farm:south"));
        },
        EnsuredApiKey::Existing(key) => {
            panic!(
                "a key bound to another purpose was reused: {:?}",
                key.purpose
            )
        },
    }

    let unbound = ctx
        .service
        .ensure_for_admin(params(&ctx.robot, &limits), ctx.admin(None), renew)
        .await
        .expect("no purpose");
    assert!(
        matches!(unbound, EnsuredApiKey::Issued(ref key) if key.record.purpose.is_none()),
        "a purpose-bound key is not reused for an unbound request: {unbound:?}"
    );
}

#[tokio::test]
async fn ensure_refuses_an_unlisted_purpose_before_writing() {
    let ctx = setup().await;
    let limits = ApiKeyLimits::default();

    assert_validation(
        ctx.service
            .ensure_for_admin(
                params(&ctx.robot, &limits),
                ctx.admin(Some("orchard:1")),
                TimeDelta::zero(),
            )
            .await,
        "issuable_purposes",
    );
    assert_eq!(ctx.key_count(&ctx.robot).await, 0);
}
