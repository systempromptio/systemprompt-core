//! A topic audience of everyone never widens a project-scoped fact to a
//! caller outside the project: every read kind hides it from a non-member,
//! a member still reads it, and an org fact under the same topic stays
//! visible to everyone.

use std::sync::Arc;

use chrono::Utc;
use systemprompt_brain::BrainError;
use systemprompt_brain::models::FactFilter;
use systemprompt_brain::notice_visibility::FactNoticeVisibility;
use systemprompt_brain::repository::WorkingSetRepository;
use systemprompt_brain::service::{BrainCaller, FACT_SUBJECT, GraphQuery};
use systemprompt_extension::brain::MemoryRecall;
use systemprompt_extension::{ResourceVisibility, Visibility};
use systemprompt_identifiers::{BrainFactId, UserId};
use systemprompt_models::auth::RequestActor;
use systemprompt_models::brain::{BrainFact, FactScope, RecallCtx, SubjectKey};
use systemprompt_models::notifications::SubjectRef;

use crate::events::{entered, price};
use crate::harness::Harness;
use crate::personal_scope::mcp_search;
use crate::plane::{PRICING, kind};
use crate::recall_seed::refresh_working_set;
use crate::recall_support::{ids, principal, request};

const PROJECT: &str = "apollo";

fn reader(user: &UserId, project: Option<&str>) -> BrainCaller {
    Harness::caller(user, &[])
        .with_actor(RequestActor::Human)
        .with_project(project.map(str::to_owned))
}

async fn confirmed(
    h: &Harness,
    author: &UserId,
    admin: &UserId,
    product: &str,
    scope: FactScope,
) -> BrainFact {
    let mut fields = price(product, "emea", "100");
    fields.as_object_mut().expect("object").remove("subject");
    h.emit(&entered(author, kind(PRICING), product, fields, scope))
        .await;
    h.drain().await;
    let fact = h.only_fact(product).await;
    h.service
        .confirm(&Harness::caller(admin, &["admin"]), &fact.id)
        .await
        .expect("an admin confirms the fact");
    refresh_working_set(h).await;
    fact
}

async fn listed(h: &Harness, caller: &BrainCaller) -> Vec<BrainFactId> {
    h.service
        .search(caller, &FactFilter::new())
        .await
        .expect("search")
        .facts
        .into_iter()
        .map(|fact| fact.id)
        .collect()
}

async fn graph_count(h: &Harness, caller: &BrainCaller, product: &str) -> u32 {
    let query = GraphQuery {
        subject: Some(SubjectKey::new("product", product)),
        kind: None,
        topic: None,
        depth: 1,
        limit: 50,
    };
    h.service
        .graph(caller, &query)
        .await
        .expect("graph")
        .nodes
        .into_iter()
        .find(|node| node.subject_kind == "product" && node.subject_id == product)
        .map_or(0, |node| node.fact_count)
}

async fn disputes_text(h: &Harness, caller: &BrainCaller) -> String {
    format!(
        "{:?}",
        h.service
            .disputes(caller, None, None, 20)
            .await
            .expect("disputes")
    )
}

async fn recalled(h: &Harness, user: &UserId, project: Option<&str>) -> Vec<BrainFactId> {
    ids(&h
        .recall()
        .recall(&request(principal(user, project), "acme"))
        .await
        .expect("recall"))
}

#[tokio::test]
async fn a_project_fact_under_an_everyone_topic_stays_with_the_projects_members() {
    let h = Harness::new("brain_project_topic_scope").await;
    let author = h.user("author", &[]).await;
    let member = h.user("member", &[]).await;
    let stranger = h.user("stranger", &[]).await;
    let admin = h.user("admin", &["admin"]).await;
    h.projects.hold(&member, PROJECT);
    let fact = confirmed(
        &h,
        &author,
        &admin,
        "acme",
        FactScope::Project(PROJECT.to_owned()),
    )
    .await;
    assert!(
        !fact.topics.is_empty(),
        "the pricing kind carries the finance topic, whose audience is everyone"
    );
    assert_eq!(
        WorkingSetRepository::keys_for(&h.pg, &fact.id)
            .await
            .expect("keys"),
        vec![format!("project:{PROJECT}")],
        "the everyone audience adds no org key to a project fact"
    );

    let inside = reader(&member, Some(PROJECT));
    assert!(listed(&h, &inside).await.contains(&fact.id));
    assert!(h.service.get(&inside, &fact.id).await.is_ok());
    assert!(h.service.timeline(&inside, &fact.id).await.is_ok());
    let ctx = RecallCtx::new(member.clone(), RequestActor::Human, Utc::now());
    assert!(h.service.why(&inside, &fact.id, &ctx).await.is_ok());
    assert_eq!(graph_count(&h, &inside, "acme").await, 1);
    assert!(
        recalled(&h, &member, Some(PROJECT))
            .await
            .contains(&fact.id)
    );
    for project in [None, Some(PROJECT)] {
        assert!(!recalled(&h, &stranger, project).await.contains(&fact.id));
    }
    h.service
        .dispute(&inside, &fact.id, "wrong price")
        .await
        .expect("a member disputes the fact");
    assert!(disputes_text(&h, &inside).await.contains(fact.id.as_str()));
    let inside_totals = h.service.overview(&inside).await.expect("overview").totals;

    for outside in [reader(&stranger, None), reader(&stranger, Some(PROJECT))] {
        assert!(!listed(&h, &outside).await.contains(&fact.id));
        let read = h.service.get(&outside, &fact.id).await;
        assert!(matches!(read, Err(BrainError::NotFound(_))), "{read:?}");
        let timeline = h.service.timeline(&outside, &fact.id).await;
        assert!(
            matches!(timeline, Err(BrainError::NotFound(_))),
            "{timeline:?}"
        );
        let ctx = RecallCtx::new(stranger.clone(), RequestActor::Human, Utc::now());
        let why = h.service.why(&outside, &fact.id, &ctx).await;
        assert!(matches!(why, Err(BrainError::NotFound(_))), "{why:?}");
        assert_eq!(graph_count(&h, &outside, "acme").await, 0);
        assert!(!disputes_text(&h, &outside).await.contains(fact.id.as_str()));
        assert_ne!(
            h.service.overview(&outside).await.expect("overview").totals,
            inside_totals,
            "the overview counts no project fact for a non-member"
        );
    }
    assert_eq!(mcp_search(&h, &stranger, None).await, 0);
    assert_eq!(mcp_search(&h, &stranger, Some(PROJECT)).await, 0);
    assert_eq!(
        mcp_search(&h, &member, Some(PROJECT)).await,
        1,
        "negative control: a member's MCP search naming the project finds it"
    );

    let notices = FactNoticeVisibility::new(Arc::new(h.service.clone()));
    assert_eq!(
        notices
            .visible_many(
                &SubjectRef::new(FACT_SUBJECT, fact.id.as_str()),
                &[member.clone(), stranger.clone()]
            )
            .await
            .expect("a fact notice check never errors"),
        vec![
            Visibility::Visible {
                excerpt_allowed: true
            },
            Visibility::Hidden
        ],
        "a notice about the fact reaches the member and not the stranger"
    );
    h.finish().await;
}

#[tokio::test]
async fn an_org_fact_under_an_everyone_topic_still_reaches_everyone() {
    let h = Harness::new("brain_org_topic_scope").await;
    let stranger = h.user("stranger", &[]).await;
    let admin = h.user("admin", &["admin"]).await;
    let fact = confirmed(&h, &admin, &admin, "acme", FactScope::Org).await;
    assert!(!fact.topics.is_empty());

    let outside = reader(&stranger, None);
    assert!(listed(&h, &outside).await.contains(&fact.id));
    assert!(h.service.get(&outside, &fact.id).await.is_ok());
    assert!(h.service.timeline(&outside, &fact.id).await.is_ok());
    assert!(recalled(&h, &stranger, None).await.contains(&fact.id));
    assert_eq!(mcp_search(&h, &stranger, None).await, 1);
    h.finish().await;
}
