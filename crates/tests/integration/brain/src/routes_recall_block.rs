use std::collections::BTreeMap;

use anyhow::Result;
use axum::http::{Method, StatusCode};
use chrono::Utc;
use serde_json::{Value, json};
use systemprompt_brain::NewRecall;
use systemprompt_brain::repository::RecallRepository;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{BrainFactId, BrainRecallId, UserId};
use systemprompt_models::brain::{FactRef, FactStatus, RecallAudit};
use systemprompt_models::origin::ClientKind;
use systemprompt_test_fixtures::credential::seed_user_row_with_roles;

use crate::routes_facts::{BrainFixture, brain_fixture, call, owner, seed_personal_fact};

const BLOCK: &str = "what the model was sent";

async fn receipt(pool: &DbPool, principal: &UserId, facts: &[&BrainFactId]) -> Result<String> {
    let audit = RecallAudit {
        recall_id: BrainRecallId::generate(),
        injected: facts
            .iter()
            .map(|id| FactRef {
                id: (*id).clone(),
                revision: 1,
            })
            .collect(),
        withheld: BTreeMap::new(),
        tokens: 0,
        as_of: Utc::now(),
    };
    let recall = NewRecall::builder(principal.clone(), ClientKind::Other, audit)
        .rendered_block(BLOCK)
        .build();
    let id = RecallRepository::record(&*pool.write_pool(), &recall).await?;
    Ok(format!("/recalls/{id}"))
}

async fn read(fx: &BrainFixture, reader: &UserId, uri: &str) -> Result<Value> {
    let (status, body) = call(&fx.kernel, reader, Method::GET, uri, None).await?;
    assert_eq!(status, StatusCode::OK, "{body}");
    Ok(body)
}

async fn admin(pool: &DbPool) -> Result<UserId> {
    let id = UserId::generate();
    let email = format!("{}@brain-block-admin.test", id.as_str());
    seed_user_row_with_roles(pool, &id, &email, &["admin".to_owned()]).await?;
    Ok(id)
}

#[tokio::test]
async fn a_fact_retracted_after_the_recall_withholds_the_block_from_its_principal() -> Result<()> {
    let fx = brain_fixture().await?;
    let alice = owner(&fx.pool, "brain-block-retract").await?;
    let fact = seed_personal_fact(&fx.pool, &alice.user_id, FactStatus::Confirmed).await?;
    let uri = receipt(&fx.pool, &alice.user_id, &[&fact]).await?;

    let before = read(&fx, &alice.user_id, &uri).await?;
    assert_eq!(
        before["rendered_block"],
        json!(BLOCK),
        "negative control: every fact is live and visible: {before}"
    );

    let (status, body) = call(
        &fx.kernel,
        &alice.user_id,
        Method::POST,
        &format!("/facts/{fact}/retract"),
        Some(json!({ "reason": "no longer true" })),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{body}");

    let after = read(&fx, &alice.user_id, &uri).await?;
    assert!(
        after.get("rendered_block").is_none(),
        "a retracted fact withholds the whole block: {after}"
    );
    assert_eq!(
        after["injected"].as_array().map(Vec::len),
        Some(1),
        "the receipt still lists the ref: {after}"
    );
    Ok(())
}

#[tokio::test]
async fn an_admin_reads_another_persons_block_only_when_they_may_see_every_fact_in_it() -> Result<()>
{
    let fx = brain_fixture().await?;
    let alice = owner(&fx.pool, "brain-block-admin").await?;
    let admin = admin(&fx.pool).await?;
    let personal = seed_personal_fact(&fx.pool, &alice.user_id, FactStatus::Confirmed).await?;
    let with_personal = receipt(&fx.pool, &alice.user_id, &[&personal]).await?;
    let with_nothing = receipt(&fx.pool, &alice.user_id, &[]).await?;

    let own = read(&fx, &alice.user_id, &with_personal).await?;
    assert_eq!(
        own["rendered_block"],
        json!(BLOCK),
        "negative control: the principal reads their own block: {own}"
    );

    let seen = read(&fx, &admin, &with_personal).await?;
    assert!(
        seen.get("rendered_block").is_none(),
        "an admin's roles do not open another person's personal fact: {seen}"
    );
    assert_eq!(
        seen["injected"][0]["statement"],
        Value::Null,
        "nor its statement: {seen}"
    );

    let empty = read(&fx, &admin, &with_nothing).await?;
    assert_eq!(
        empty["rendered_block"],
        json!(BLOCK),
        "a block that carries no fact the admin cannot see is returned: {empty}"
    );
    Ok(())
}
