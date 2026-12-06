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
    seed_recall_of(pool, principal, Vec::new()).await
}

async fn seed_recall_of(
    pool: &DbPool,
    principal: &UserId,
    injected: Vec<FactRef>,
) -> Result<BrainRecallId> {
    let audit = RecallAudit {
        recall_id: BrainRecallId::generate(),
        injected,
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
    assert_eq!(
        body["rendered_block"],
        json!("private block"),
        "a block that carries no fact the principal has lost is returned: {body}"
    );

    let kept = seed_personal_fact(&fx.pool, &alice.user_id, FactStatus::Confirmed).await?;
    let moved_away = seed_personal_fact(&fx.pool, &bob.user_id, FactStatus::Confirmed).await?;
    let lost = seed_recall_of(
        &fx.pool,
        &alice.user_id,
        vec![
            FactRef {
                id: kept,
                revision: 1,
            },
            FactRef {
                id: moved_away,
                revision: 1,
            },
        ],
    )
    .await?;
    let (status, body) = call(
        &fx.kernel,
        &alice.user_id,
        Method::GET,
        &format!("/recalls/{lost}"),
        None,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.get("rendered_block").is_none(),
        "one fact the principal can no longer see withholds the whole block: {body}"
    );
    assert_eq!(
        body["injected"].as_array().map(Vec::len),
        Some(2),
        "the receipt still lists both refs: {body}"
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

async fn seed_shared_fact(
    pool: &DbPool,
    author: &UserId,
    scope: FactScope,
) -> Result<(BrainFactId, String)> {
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
        scope,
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
    let (id, subject) = seed_shared_fact(&fx.pool, &author.user_id, FactScope::Org).await?;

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
    let (shared, subject) = seed_shared_fact(&fx.pool, &author.user_id, FactScope::Org).await?;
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

#[tokio::test]
async fn a_project_fact_stays_hidden_from_a_caller_who_names_a_project_they_do_not_hold()
-> Result<()> {
    let fx = brain_fixture().await?;
    let author = owner(&fx.pool, "brain-project-author").await?;
    let me = owner(&fx.pool, "brain-project-reader").await?;
    let project = format!("proj-{}", Uuid::new_v4().simple());
    let (id, subject) = seed_shared_fact(
        &fx.pool,
        &author.user_id,
        FactScope::Project(project.clone()),
    )
    .await?;
    let user = &me.user_id;
    let path = subject.replacen(':', "/", 1);

    let uri = format!("/subjects/{path}?project={project}");
    let (status, page) = call(&fx.kernel, user, Method::GET, &uri, None).await?;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(
        listed_flag(&page, &id),
        None,
        "naming a project the caller does not hold lists none of its facts: {page}"
    );

    let uri = format!("/facts/{id}?project={project}");
    let (status, body) = call(&fx.kernel, user, Method::GET, &uri, None).await?;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    let uri = format!("/facts/{id}/timeline?project={project}");
    let (status, body) = call(&fx.kernel, user, Method::GET, &uri, None).await?;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    let (status, body) = call(&fx.kernel, user, Method::GET, &format!("/facts/{id}"), None).await?;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "negative control: outside its project it stays hidden too: {body}"
    );
    Ok(())
}

// Why: one scan reads ten rows at limit 1. Another test's dispute on a shared
// fact is visible to this reader and may land among the hidden ones, which
// splits them in two; with twenty-four, one side still holds ten in a row.
const HIDDEN_DISPUTES: usize = 24;

#[tokio::test]
async fn a_dispute_page_stops_after_a_bounded_scan_and_its_cursor_continues() -> Result<()> {
    let fx = brain_fixture().await?;
    let me = owner(&fx.pool, "brain-dispute-scan-me").await?;
    let stranger = owner(&fx.pool, "brain-dispute-scan-stranger").await?;

    let mine = seed_personal_fact(&fx.pool, &me.user_id, FactStatus::Confirmed).await?;
    let (status, created) = call(
        &fx.kernel,
        &me.user_id,
        Method::POST,
        &format!("/facts/{mine}/dispute"),
        Some(json!({"reason": "mine"})),
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let my_dispute = created["dispute_id"]
        .as_str()
        .context("dispute id")?
        .to_owned();

    for n in 0..HIDDEN_DISPUTES {
        let hidden = seed_personal_fact(&fx.pool, &stranger.user_id, FactStatus::Confirmed).await?;
        let (status, body) = call(
            &fx.kernel,
            &stranger.user_id,
            Method::POST,
            &format!("/facts/{hidden}/dispute"),
            Some(json!({"reason": format!("hidden {n}")})),
        )
        .await?;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    let mut uri = "/disputes?limit=1".to_owned();
    let mut short_with_cursor = false;
    let mut reached = false;
    for _ in 0..200 {
        let (status, page) = call(&fx.kernel, &me.user_id, Method::GET, &uri, None).await?;
        assert_eq!(status, StatusCode::OK, "{page}");
        let disputes = page["disputes"].as_array().context("disputes")?;
        assert!(disputes.len() <= 1, "{page}");
        if disputes.iter().any(|d| d["id"] == json!(my_dispute)) {
            assert!(
                short_with_cursor,
                "the hidden disputes newer than mine take more than one bounded scan"
            );
            reached = true;
            break;
        }
        let next = page["next"]
            .as_str()
            .context("the scan stopped before mine without a cursor")?;
        short_with_cursor |= disputes.is_empty();
        uri = format!("/disputes?limit=1&after={next}");
    }
    anyhow::ensure!(
        reached,
        "the caller's own dispute was never reached by following the cursor"
    );
    Ok(())
}

async fn open_dispute(
    fx_kernel: &systemprompt_runtime::Kernel,
    user: &UserId,
    fact: &BrainFactId,
) -> Result<String> {
    let (status, created) = call(
        fx_kernel,
        user,
        Method::POST,
        &format!("/facts/{fact}/dispute"),
        Some(json!({"reason": "out of date"})),
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    Ok(created["dispute_id"]
        .as_str()
        .context("dispute id")?
        .to_owned())
}

async fn dispute_flags(
    kernel: &systemprompt_runtime::Kernel,
    user: &UserId,
    ids: &[&str],
) -> Result<Vec<Value>> {
    let mut found: Vec<Option<Value>> = vec![None; ids.len()];
    let mut uri = "/disputes?limit=500".to_owned();
    for _ in 0..50 {
        let (status, page) = call(kernel, user, Method::GET, &uri, None).await?;
        assert_eq!(status, StatusCode::OK, "{page}");
        for dispute in page["disputes"].as_array().context("disputes")? {
            if let Some(i) = ids.iter().position(|id| dispute["id"] == json!(id)) {
                found[i] = Some(dispute["can_govern"].clone());
            }
        }
        if found.iter().all(Option::is_some) {
            break;
        }
        let Some(next) = page["next"].as_str() else {
            break;
        };
        uri = format!("/disputes?limit=500&after={next}");
    }
    found
        .into_iter()
        .map(|flag| flag.context("every dispute is listed for its reader"))
        .collect()
}

#[tokio::test]
async fn a_dispute_says_whether_its_reader_may_resolve_it() -> Result<()> {
    let fx = brain_fixture().await?;
    let author = owner(&fx.pool, "brain-dispute-flag-author").await?;
    let me = owner(&fx.pool, "brain-dispute-flag-me").await?;
    let user = &me.user_id;
    let mine = seed_personal_fact(&fx.pool, user, FactStatus::Confirmed).await?;
    let (shared, _) = seed_shared_fact(&fx.pool, &author.user_id, FactScope::Org).await?;
    let on_mine = open_dispute(&fx.kernel, user, &mine).await?;
    let on_shared = open_dispute(&fx.kernel, user, &shared).await?;

    let flags = dispute_flags(&fx.kernel, user, &[&on_mine, &on_shared]).await?;
    assert_eq!(
        flags[0],
        json!(true),
        "the owner may resolve a dispute on their fact"
    );
    assert_eq!(
        flags[1],
        json!(false),
        "a shared fact is not the reader's to resolve"
    );

    let resolve = json!({"fact_id": shared.as_str(), "outcome": "dismissed", "note": "no"});
    let (status, body) = call(
        &fx.kernel,
        user,
        Method::POST,
        &format!("/disputes/{on_shared}/resolve"),
        Some(resolve),
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "can_govern false means refused: {body}"
    );
    assert_eq!(body["error_key"], json!("brain_forbidden"), "{body}");

    let resolve = json!({"fact_id": mine.as_str(), "outcome": "dismissed", "note": "still true"});
    let (status, body) = call(
        &fx.kernel,
        user,
        Method::POST,
        &format!("/disputes/{on_mine}/resolve"),
        Some(resolve),
    )
    .await?;
    assert_eq!(status, StatusCode::NO_CONTENT, "negative control: {body}");
    Ok(())
}
