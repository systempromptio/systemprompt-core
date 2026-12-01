//! Admin API-key issuance with a caller `purpose`: the key stores it and the
//! administrator who issued it, and a purpose the allowlist or the domain rule
//! refuses is refused by the route before any key exists. The fixture profile
//! lists `farm:*` and `workflow:*:write`.
//!
//! The router is mounted without the admin authorization policy (that layer is
//! installed by the server's protocol routes), so the non-admin 403 is covered
//! where `AuthzPolicy::admin()` is exercised, in
//! `tests/unit/entry/api/src/middleware/authz_policy.rs`.

use axum::{Extension, Router};
use http_body_util::BodyExt;
use std::sync::Arc;
use systemprompt_identifiers::UserId;
use systemprompt_identity_entry::http::admin_keys;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{AppContextSeeds as _, seed_user_row, user_repository};
use systemprompt_users::{ApiKeyLifetime, ApiKeyService, NewServiceAccount};
use tower::ServiceExt;
use uuid::Uuid;

use super::common::{json_post, request_context, setup_ctx};

fn app(ctx: &AppContext, admin_user: &UserId) -> Router {
    let state = admin_keys::ApiKeysState {
        keys: Arc::new(ApiKeyService::new(
            user_repository(ctx),
            ApiKeyLifetime::from_max_days(ctx.config().api_key_max_lifetime_days),
        )),
        subjects: ctx
            .kernel()
            .state()
            .find::<Arc<systemprompt_governance::authz::SubjectProviderSet>>()
            .cloned()
            .expect("subject providers"),
        issuable: ctx.config().api_key_issuable_purposes.clone(),
    };
    Router::new()
        .nest("/api-keys", admin_keys::router(state))
        .layer(Extension(request_context(admin_user.as_str())))
}

async fn json_body(
    resp: axum::http::Response<axum::body::Body>,
) -> anyhow::Result<(u16, serde_json::Value)> {
    let status = resp.status().as_u16();
    let bytes = resp.into_body().collect().await?.to_bytes();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let value = serde_json::from_str(&text)
        .unwrap_or_else(|_| serde_json::json!({"_raw": text, "_status": status}));
    Ok((status, value))
}

struct Fixture {
    ctx: Arc<AppContext>,
    admin: UserId,
    person: UserId,
    account: UserId,
}

async fn fixture() -> anyhow::Result<Fixture> {
    let (pool, ctx) = setup_ctx().await?;
    let admin = UserId::new(format!("admin-{}", Uuid::new_v4().simple()));
    seed_user_row(&pool, &admin, &format!("{}@keys.invalid", admin.as_str())).await?;
    let person = UserId::new(format!("person-{}", Uuid::new_v4().simple()));
    seed_user_row(&pool, &person, &format!("{}@keys.invalid", person.as_str())).await?;
    let account = user_repository(&ctx)
        .ensure_service_account(NewServiceAccount {
            name: format!("purpose-bot-{}", Uuid::new_v4().simple()),
            email: format!("svc-{}@svc.invalid", Uuid::new_v4().simple()),
            created_by: admin.clone(),
        })
        .await?
        .user
        .id;
    Ok(Fixture {
        ctx,
        admin,
        person,
        account,
    })
}

async fn issue(
    f: &Fixture,
    target: &str,
    purpose: Option<&str>,
) -> anyhow::Result<(u16, serde_json::Value)> {
    let mut body = serde_json::json!({
        "name": format!("k-{}", Uuid::new_v4().simple()),
        "target_user_id": target,
    });
    if let Some(purpose) = purpose {
        body["purpose"] = serde_json::json!(purpose);
    }
    let resp = app(&f.ctx, &f.admin)
        .oneshot(json_post("/api-keys", body))
        .await?;
    json_body(resp).await
}

fn service(f: &Fixture) -> ApiKeyService {
    ApiKeyService::new(user_repository(&f.ctx), ApiKeyLifetime::unbounded())
}

#[tokio::test]
async fn admin_keys_purpose_is_stored_and_returned_for_a_service_account() -> anyhow::Result<()> {
    let f = fixture().await?;
    let (status, issued) = issue(&f, f.account.as_str(), Some("farm:t1")).await?;
    assert_eq!(status, 201, "{issued}");
    assert_eq!(issued["purpose"].as_str(), Some("farm:t1"), "{issued}");
    assert_eq!(
        issued["issued_by"].as_str(),
        Some(f.admin.as_str()),
        "{issued}"
    );

    let stored = service(&f).list_for_user(&f.account).await?;
    assert_eq!(stored.len(), 1, "exactly the issued key is stored");
    assert_eq!(stored[0].purpose.as_deref(), Some("farm:t1"));
    assert_eq!(stored[0].issued_by.as_ref(), Some(&f.admin));
    assert_eq!(
        stored[0].user_id.as_str(),
        f.account.as_str(),
        "the key belongs to the target, not to the issuing admin"
    );
    Ok(())
}

#[tokio::test]
async fn admin_keys_purpose_on_a_person_is_a_400_and_leaves_no_key() -> anyhow::Result<()> {
    let f = fixture().await?;
    let (status, body) = issue(&f, f.person.as_str(), Some("farm:t1")).await?;
    assert_eq!(status, 400, "{body}");
    assert!(
        service(&f).list_for_user(&f.person).await?.is_empty(),
        "a refused request must not create a key"
    );
    Ok(())
}

#[tokio::test]
async fn admin_keys_purpose_outside_the_allowlist_is_a_400() -> anyhow::Result<()> {
    let f = fixture().await?;
    for purpose in [
        "document_download:doc-1@3",
        "workflow:def-1",
        "farm:",
        "free text",
    ] {
        let (status, body) = issue(&f, f.account.as_str(), Some(purpose)).await?;
        assert_eq!(status, 400, "{purpose:?}: {body}");
    }
    assert!(
        service(&f).list_for_user(&f.account).await?.is_empty(),
        "a refused request must not create a key"
    );
    Ok(())
}

#[tokio::test]
async fn admin_keys_purpose_on_a_missing_target_is_a_404() -> anyhow::Result<()> {
    let f = fixture().await?;
    let missing = format!("ghost-{}", Uuid::new_v4().simple());
    let (status, body) = issue(&f, &missing, Some("farm:t1")).await?;
    assert_eq!(status, 404, "{body}");
    Ok(())
}

#[tokio::test]
async fn admin_keys_purpose_absent_still_issues_a_key_without_one() -> anyhow::Result<()> {
    let f = fixture().await?;
    for target in [&f.person, &f.account] {
        let (status, issued) = issue(&f, target.as_str(), None).await?;
        assert_eq!(status, 201, "{issued}");
        assert!(issued["purpose"].is_null(), "{issued}");
        assert_eq!(
            issued["issued_by"].as_str(),
            Some(f.admin.as_str()),
            "{issued}"
        );
        assert!(
            service(&f).list_for_user(target).await?[0]
                .purpose
                .is_none(),
            "no purpose is stored when none was asked"
        );
    }
    Ok(())
}
