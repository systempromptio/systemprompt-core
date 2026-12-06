//! `POST /api-keys` with a caller purpose: an administrator binds a purpose
//! the profile lists to a service account's key and is recorded as its
//! issuer; every refusal leaves the target without a key.

use std::sync::Arc;

use axum::{Extension, Router};
use systemprompt_identifiers::UserId;
use systemprompt_identity_entry::http::admin_keys;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    AppContextSeeds as _, seed_user_row, seed_user_row_with_roles, user_repository,
};
use systemprompt_users::{ApiKeyLifetime, ApiKeyService, NewServiceAccount};
use tower::ServiceExt;
use uuid::Uuid;

use super::common::{api_keys_router, json_post, read_json, request_context, setup_ctx};

struct World {
    ctx: Arc<AppContext>,
    admin: UserId,
    member: UserId,
    robot: UserId,
    human: UserId,
}

async fn world() -> anyhow::Result<World> {
    let (pool, ctx) = setup_ctx().await?;
    let tag = Uuid::new_v4().simple().to_string();
    let admin = UserId::new(format!("operator-{tag}"));
    seed_user_row_with_roles(
        &pool,
        &admin,
        &format!("operator-{tag}@example.invalid"),
        &["admin".to_owned(), "user".to_owned()],
    )
    .await?;
    let member = UserId::new(format!("member-{tag}"));
    seed_user_row(&pool, &member, &format!("member-{tag}@example.invalid")).await?;
    let human = UserId::new(format!("person-{tag}"));
    seed_user_row(&pool, &human, &format!("person-{tag}@example.invalid")).await?;
    let robot = user_repository(&ctx)
        .ensure_service_account(NewServiceAccount {
            name: format!("harvester-{tag}"),
            email: format!("harvester-{tag}@example.invalid"),
            created_by: admin.clone(),
        })
        .await?
        .user
        .id;
    Ok(World {
        ctx,
        admin,
        member,
        robot,
        human,
    })
}

fn app(ctx: &AppContext, caller: &UserId) -> Router {
    let state = admin_keys::ApiKeysState {
        keys: Arc::new(ApiKeyService::new(
            user_repository(ctx),
            ApiKeyLifetime::from_max_days(ctx.config().api_key_max_lifetime_days),
        )),
        users: user_repository(ctx),
        subjects: ctx
            .kernel()
            .state()
            .find::<Arc<systemprompt_governance::authz::SubjectProviderSet>>()
            .cloned()
            .expect("subject providers"),
        issuable: ctx.config().api_key_issuable_purposes.clone(),
    };
    Router::new()
        .nest("/api-keys", api_keys_router(state))
        .layer(Extension(request_context(caller.as_str())))
}

impl World {
    async fn issue(
        &self,
        caller: &UserId,
        target: &UserId,
        purpose: &str,
    ) -> anyhow::Result<(u16, serde_json::Value)> {
        let resp = app(&self.ctx, caller)
            .oneshot(json_post(
                "/api-keys",
                serde_json::json!({
                    "name": "broker",
                    "target_user_id": target.as_str(),
                    "purpose": purpose,
                }),
            ))
            .await?;
        let status = resp.status().as_u16();
        Ok((status, read_json(resp).await?))
    }

    async fn keys(&self, user: &UserId) -> anyhow::Result<Vec<systemprompt_users::UserApiKey>> {
        Ok(user_repository(&self.ctx)
            .list_api_keys_for_user(user)
            .await?)
    }
}

#[tokio::test]
async fn an_admin_binds_a_listed_purpose_and_is_recorded_as_issuer() -> anyhow::Result<()> {
    let w = world().await?;

    let (status, body) = w.issue(&w.admin, &w.robot, "farm:north").await?;

    assert_eq!(status, 201, "{body}");
    assert_eq!(body["purpose"].as_str(), Some("farm:north"), "{body}");
    assert_eq!(body["issued_by"].as_str(), Some(w.admin.as_str()), "{body}");
    let stored = w.keys(&w.robot).await?;
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].purpose.as_deref(), Some("farm:north"));
    assert_eq!(stored[0].issued_by.as_ref(), Some(&w.admin));
    Ok(())
}

#[tokio::test]
async fn an_unlisted_purpose_is_a_400_and_creates_no_key() -> anyhow::Result<()> {
    let w = world().await?;

    let (status, body) = w.issue(&w.admin, &w.robot, "orchard:north").await?;

    assert_eq!(status, 400, "{body}");
    assert!(
        w.keys(&w.robot).await?.is_empty(),
        "a refusal creates no key"
    );
    Ok(())
}

#[tokio::test]
async fn a_non_admin_cannot_bind_a_purpose() -> anyhow::Result<()> {
    let w = world().await?;

    let (status, body) = w.issue(&w.member, &w.robot, "farm:north").await?;

    assert_eq!(status, 403, "{body}");
    assert!(
        w.keys(&w.robot).await?.is_empty(),
        "a refusal creates no key"
    );
    Ok(())
}

#[tokio::test]
async fn a_human_account_cannot_carry_a_purpose() -> anyhow::Result<()> {
    let w = world().await?;

    let (status, body) = w.issue(&w.admin, &w.human, "farm:north").await?;

    assert_eq!(status, 400, "{body}");
    assert!(
        w.keys(&w.human).await?.is_empty(),
        "a refusal creates no key"
    );
    Ok(())
}
