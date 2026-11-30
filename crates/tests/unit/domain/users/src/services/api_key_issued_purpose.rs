//! The caller purpose an administrator may bind to an issued key: only the
//! `farm:<id>` and `workflow:<id>:write` families, and only on a service
//! account's key.

use std::sync::Arc;
use systemprompt_identifiers::UserId;
use systemprompt_test_fixtures::{ensure_test_bootstrap, seed_user_row, test_db_pool};
use systemprompt_users::{
    ApiKeyLifetime, ApiKeyService, NewServiceAccount, UserError, UserRepository,
    validate_issued_purpose,
};
use uuid::Uuid;

fn refused(purpose: &str) -> String {
    match validate_issued_purpose(purpose) {
        Err(UserError::Validation(message)) => message,
        other => panic!("{purpose:?} must be refused as a validation error, got {other:?}"),
    }
}

#[test]
fn issued_purpose_accepts_a_farm_caller() {
    validate_issued_purpose("farm:tenant-a").expect("farm caller");
}

#[test]
fn issued_purpose_accepts_a_workflow_write_back() {
    validate_issued_purpose("workflow:def-1:write").expect("workflow write-back");
}

#[test]
fn issued_purpose_refuses_an_empty_farm_id() {
    refused("farm:");
    refused("farm");
    refused("");
}

#[test]
fn issued_purpose_refuses_a_workflow_without_write_or_id() {
    refused("workflow:def-1");
    refused("workflow:def-1:read");
    refused("workflow::write");
    refused("workflow:");
}

#[test]
fn issued_purpose_refuses_document_capabilities_and_free_text() {
    refused("document_download:doc-1@3");
    refused("document_upload:doc-1");
    refused("anything");
    refused("FARM:tenant-a");
    refused(" farm:tenant-a");
}

#[test]
fn issued_purpose_refuses_an_overlong_value_without_echoing_it() {
    let at_limit = format!("farm:{}", "a".repeat(256 - "farm:".len()));
    assert_eq!(at_limit.len(), 256);
    validate_issued_purpose(&at_limit).expect("256 bytes is within the limit");

    let overlong = format!("farm:{}", "z".repeat(300));
    let message = refused(&overlong);
    assert!(
        !message.contains(&"z".repeat(32)),
        "the refusal must not echo the value: {message}"
    );
}

#[test]
fn issued_purpose_refuses_a_control_character() {
    refused("farm:tenant\n-a");
    refused("workflow:def\u{0}1:write");
    refused("farm:tenant-a\t");
}

struct Ctx {
    service: ApiKeyService,
    repo: UserRepository,
    person: UserId,
}

async fn setup() -> Ctx {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let person = UserId::new(Uuid::new_v4().to_string());
    let email = format!("purpose-{}@key.invalid", Uuid::new_v4().simple());
    seed_user_row(&pool, &person, &email).await.expect("user");
    Ctx {
        service: ApiKeyService::new(
            Arc::new(UserRepository::new(&pool)),
            ApiKeyLifetime::unbounded(),
        ),
        repo: UserRepository::new(&pool),
        person,
    }
}

async fn service_account(ctx: &Ctx) -> UserId {
    ctx.repo
        .ensure_service_account(NewServiceAccount {
            name: "purpose-bot".to_owned(),
            email: format!("svc-{}@svc.invalid", Uuid::new_v4().simple()),
            created_by: ctx.person.clone(),
        })
        .await
        .expect("service account")
        .user
        .id
}

#[tokio::test]
async fn issued_purpose_on_a_person_is_refused() {
    let ctx = setup().await;
    let result = ctx
        .service
        .authorize_issued_purpose(&ctx.person, Some("farm:tenant-a"))
        .await;
    assert!(
        matches!(result, Err(UserError::Validation(_))),
        "a person's key must not carry a purpose, got {result:?}"
    );
}

#[tokio::test]
async fn issued_purpose_on_a_service_account_is_admitted() {
    let ctx = setup().await;
    let account = service_account(&ctx).await;
    ctx.service
        .authorize_issued_purpose(&account, Some("farm:tenant-a"))
        .await
        .expect("farm caller on a service account");
    ctx.service
        .authorize_issued_purpose(&account, Some("workflow:def-1:write"))
        .await
        .expect("workflow write-back on a service account");
}

#[tokio::test]
async fn issued_purpose_grammar_is_checked_on_a_service_account_too() {
    let ctx = setup().await;
    let account = service_account(&ctx).await;
    let result = ctx
        .service
        .authorize_issued_purpose(&account, Some("document_download:doc-1@3"))
        .await;
    assert!(
        matches!(result, Err(UserError::Validation(_))),
        "a document capability must be refused even for a service account, got {result:?}"
    );
}

#[tokio::test]
async fn issued_purpose_on_a_missing_target_is_not_found() {
    let ctx = setup().await;
    let missing = UserId::new(Uuid::new_v4().to_string());
    let result = ctx
        .service
        .authorize_issued_purpose(&missing, Some("farm:tenant-a"))
        .await;
    assert!(
        matches!(&result, Err(UserError::NotFound(id)) if *id == missing),
        "an unknown target must be reported as not found, got {result:?}"
    );
}

#[tokio::test]
async fn issued_purpose_none_is_always_admitted() {
    let ctx = setup().await;
    let account = service_account(&ctx).await;
    let missing = UserId::new(Uuid::new_v4().to_string());
    for target in [&ctx.person, &account, &missing] {
        ctx.service
            .authorize_issued_purpose(target, None)
            .await
            .expect("no purpose needs no authorisation");
    }
}
