//! The brain's read views over `/api/v1/brain`: recall receipts stay with
//! their principal, the subject graph counts only facts the caller may see,
//! a search needs words, and the overview and every fact view say what the
//! caller may govern, as the governance actions decide it.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use axum::http::{Method, StatusCode};
use chrono::Utc;
use serde_json::{Value, json};
use systemprompt_brain::repository::RecallRepository;
use systemprompt_brain::{FactRepository, NewFact, NewRecall};
use systemprompt_database::DbPool;
use systemprompt_identifiers::{BrainFactId, BrainRecallId, FactKindId, TopicId, UserId};
use systemprompt_models::brain::{
    FactCandidate, FactRef, FactScope, FactSource, FactStatus, RecallAudit, SubjectKey,
};
use systemprompt_models::origin::ClientKind;
use systemprompt_test_fixtures::credential::seed_user_row_with_roles;
use systemprompt_test_fixtures::seed_brain_fact;
use uuid::Uuid;

use crate::routes_facts::{brain_fixture, call, owner, seed_personal_fact};

async fn seed_recall(pool: &DbPool, principal: &UserId) -> Result<BrainRecallId> {
    let audit = RecallAudit {
        recall_id: BrainRecallId::generate(),
        injected: Vec::<FactRef>::new(),
        withheld: BTreeMap::new(),
        tokens: 0,
        as_of: Utc::now(),
    };
    let recall = NewRecall::builder(principal.clone(), ClientKind::Other, audit)
        .rendered_block("private block")
        .build();
    Ok(RecallRepository::record(&*pool.write_pool(), &recall).await?)
}

fn subjects_of(graph: &Value) -> Result<Vec<String>> {
    Ok(graph["nodes"]
        .as_array()
        .context("graph nodes")?
        .iter()
        .map(|node| {
            format!(
                "{}:{}",
                node["subject_kind"].as_str().unwrap_or(""),
                node["subject_id"].as_str().unwrap_or("")
            )
        })
        .collect())
}

#[tokio::test]
async fn a_non_admin_cannot_list_every_principals_recalls() -> Result<()> {
    let fx = brain_fixture().await?;
    let me = owner(&fx.pool, "brain-recalls-all").await?;

    let (status, body) = call(
        &fx.kernel,
        &me.user_id,
        Method::GET,
        "/recalls?mine=false",
        None,
    )
    .await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error_key"], json!("brain_forbidden"), "{body}");

    let (status, body) = call(&fx.kernel, &me.user_id, Method::GET, "/recalls", None).await?;
    assert_eq!(
        status,
        StatusCode::OK,
        "negative control: the caller lists their own: {body}"
    );
    Ok(())
}

#[tokio::test]
async fn another_users_recall_reads_as_not_found() -> Result<()> {
    let fx = brain_fixture().await?;
    let alice = owner(&fx.pool, "brain-recall-alice").await?;
    let bob = owner(&fx.pool, "brain-recall-bob").await?;
    let id = seed_recall(&fx.pool, &alice.user_id).await?;
    let uri = format!("/recalls/{id}");

    let (status, body) = call(&fx.kernel, &bob.user_id, Method::GET, &uri, None).await?;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error_key"], json!("recall_not_found"), "{body}");

    let (status, body) = call(&fx.kernel, &alice.user_id, Method::GET, &uri, None).await?;
    assert_eq!(
        status,
        StatusCode::OK,
        "negative control: the principal reads it: {body}"
    );
    assert_eq!(body["id"], json!(id.as_str()));
    assert!(
        body.get("rendered_block").is_none(),
        "the rendered block is never returned: {body}"
    );

    let (_, listing) = call(&fx.kernel, &bob.user_id, Method::GET, "/recalls", None).await?;
    let listed = listing["recalls"].as_array().context("recalls array")?;
    assert!(
        listed
            .iter()
            .all(|recall| recall["id"] != json!(id.as_str())),
        "another user's recall is not listed: {listing}"
    );
    Ok(())
}

#[tokio::test]
async fn the_graph_leaves_out_facts_outside_the_callers_scope() -> Result<()> {
    let fx = brain_fixture().await?;
    let alice = owner(&fx.pool, "brain-graph-alice").await?;
    let bob = owner(&fx.pool, "brain-graph-bob").await?;
    let subject = format!("service:svc-{}", Uuid::new_v4().simple());
    seed_brain_fact(&fx.pool, &alice.user_id, FactStatus::Confirmed, &subject).await?;

    let (status, graph) = call(&fx.kernel, &alice.user_id, Method::GET, "/graph", None).await?;
    assert_eq!(status, StatusCode::OK, "{graph}");
    assert!(
        subjects_of(&graph)?.contains(&subject),
        "negative control: the owner sees it: {graph}"
    );

    let (status, graph) = call(&fx.kernel, &bob.user_id, Method::GET, "/graph", None).await?;
    assert_eq!(status, StatusCode::OK, "{graph}");
    assert!(!subjects_of(&graph)?.contains(&subject), "{graph}");

    let around = format!("/graph?subject={subject}&depth=2");
    let (status, graph) = call(&fx.kernel, &bob.user_id, Method::GET, &around, None).await?;
    assert_eq!(status, StatusCode::OK, "{graph}");
    assert!(
        graph["nodes"].as_array().context("nodes")?.is_empty(),
        "{graph}"
    );
    assert!(
        graph["edges"].as_array().context("edges")?.is_empty(),
        "{graph}"
    );
    Ok(())
}

#[tokio::test]
async fn a_search_without_words_is_a_bad_request() -> Result<()> {
    let fx = brain_fixture().await?;
    let me = owner(&fx.pool, "brain-search-empty").await?;
    for uri in ["/search", "/search?q=", "/search?q=%20%20"] {
        let (status, body) = call(&fx.kernel, &me.user_id, Method::GET, uri, None).await?;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}: {body}");
        assert_eq!(body["error_key"], json!("empty_query"), "{uri}: {body}");
    }
    Ok(())
}

#[tokio::test]
async fn a_graph_deeper_than_two_is_refused() -> Result<()> {
    let fx = brain_fixture().await?;
    let me = owner(&fx.pool, "brain-graph-depth").await?;
    let (status, body) = call(&fx.kernel, &me.user_id, Method::GET, "/graph?depth=3", None).await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    Ok(())
}

async fn seed_org_fact(pool: &DbPool, author: &UserId) -> Result<(BrainFactId, String)> {
    let subject = format!("service:svc-{}", Uuid::new_v4().simple());
    let key: SubjectKey = subject.parse()?;
    let candidate = FactCandidate::builder(
        FactKindId::try_new("decision")?,
        key.clone(),
        FactSource::EnteredBy {
            user_id: author.clone(),
        },
    )
    .field("owner", json!("billing"))
    .topic(TopicId::try_new("ops")?)
    .extractor("wp7")
    .build();
    let fact = NewFact::builder(
        candidate,
        FactScope::Org,
        "Billing owns the deploy gate.",
        format!("identity:{key}:{}", Uuid::new_v4().simple()),
    )
    .status(FactStatus::Confirmed)
    .importance_base(0.5)
    .owner(author.clone())
    .build();
    let mut conn = pool.write_pool().acquire().await?;
    let id = FactRepository::insert_candidate(&mut conn, &fact).await?.id;
    Ok((id, subject))
}

async fn seed_admin(pool: &DbPool) -> Result<UserId> {
    let admin = UserId::generate();
    let email = format!("{}@brain-admin.test", admin.as_str());
    seed_user_row_with_roles(pool, &admin, &email, &["admin".to_owned()]).await?;
    Ok(admin)
}

fn listed_flag(page: &Value, id: &BrainFactId) -> Option<Value> {
    page["facts"]
        .as_array()?
        .iter()
        .find(|fact| fact["id"] == json!(id.as_str()))
        .map(|fact| fact["can_govern"].clone())
}

#[tokio::test]
async fn an_admin_reads_is_admin_and_governs_a_shared_fact() -> Result<()> {
    let fx = brain_fixture().await?;
    let author = owner(&fx.pool, "brain-can-govern-author").await?;
    let admin = seed_admin(&fx.pool).await?;
    let (id, subject) = seed_org_fact(&fx.pool, &author.user_id).await?;

    let (status, overview) = call(&fx.kernel, &admin, Method::GET, "/overview", None).await?;
    assert_eq!(status, StatusCode::OK, "{overview}");
    assert_eq!(overview["is_admin"], json!(true), "{overview}");

    let (status, fact) = call(
        &fx.kernel,
        &admin,
        Method::GET,
        &format!("/facts/{id}"),
        None,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{fact}");
    assert_eq!(
        fact["id"],
        json!(id.as_str()),
        "the view keeps the fact flattened: {fact}"
    );
    assert_eq!(fact["can_govern"], json!(true), "{fact}");

    let uri = format!("/subjects/{}", subject.replacen(':', "/", 1));
    let (status, page) = call(&fx.kernel, &admin, Method::GET, &uri, None).await?;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(listed_flag(&page, &id), Some(json!(true)), "{page}");
    Ok(())
}

#[tokio::test]
async fn a_non_admin_governs_their_own_fact_and_not_a_shared_one() -> Result<()> {
    let fx = brain_fixture().await?;
    let author = owner(&fx.pool, "brain-can-govern-shared").await?;
    let me = owner(&fx.pool, "brain-can-govern-me").await?;
    let mine = seed_personal_fact(&fx.pool, &me.user_id, FactStatus::Confirmed).await?;
    let (shared, subject) = seed_org_fact(&fx.pool, &author.user_id).await?;
    let user = &me.user_id;

    let (status, overview) = call(&fx.kernel, user, Method::GET, "/overview", None).await?;
    assert_eq!(status, StatusCode::OK, "{overview}");
    assert_eq!(overview["is_admin"], json!(false), "{overview}");

    let (status, fact) = call(
        &fx.kernel,
        user,
        Method::GET,
        &format!("/facts/{mine}"),
        None,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{fact}");
    assert_eq!(
        fact["can_govern"],
        json!(true),
        "the owner governs a personal fact: {fact}"
    );

    let (status, page) = call(&fx.kernel, user, Method::GET, "/facts?limit=500", None).await?;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(listed_flag(&page, &mine), Some(json!(true)), "{page}");

    let (status, fact) = call(
        &fx.kernel,
        user,
        Method::GET,
        &format!("/facts/{shared}"),
        None,
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::OK,
        "an org fact is visible to every caller: {fact}"
    );
    assert_eq!(fact["can_govern"], json!(false), "{fact}");

    let uri = format!("/subjects/{}", subject.replacen(':', "/", 1));
    let (status, page) = call(&fx.kernel, user, Method::GET, &uri, None).await?;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(listed_flag(&page, &shared), Some(json!(false)), "{page}");

    let (status, body) = call(
        &fx.kernel,
        user,
        Method::POST,
        &format!("/facts/{shared}/pin"),
        None,
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "can_govern false means the action is refused: {body}"
    );
    assert_eq!(body["error_key"], json!("brain_forbidden"), "{body}");

    let (status, body) = call(
        &fx.kernel,
        user,
        Method::POST,
        &format!("/facts/{mine}/pin"),
        None,
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::OK,
        "negative control: can_govern true is honoured: {body}"
    );
    Ok(())
}
