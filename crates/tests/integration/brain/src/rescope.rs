use systemprompt_brain::BrainError;
use systemprompt_brain::repository::{FactRevisionRepository, WorkingSetRepository};
use systemprompt_brain::service::BrainCaller;
use systemprompt_extension::brain::SourceVerdict;
use systemprompt_identifiers::{DocumentFolderId, UserId};
use systemprompt_models::auth::RequestActor;
use systemprompt_models::brain::{BrainFact, FactScope, FactStatus, RevisionChange, ScopeMove};

use crate::events::{Landed, entered, price};
use crate::fakes::Access;
use crate::harness::{Harness, Setup};
use crate::plane::{PRICING, kind};

const HOME: &str = "platform";
const ELSEWHERE: &str = "finance";
const ADMIN: &[&str] = &["admin"];

fn governor(user: &UserId) -> BrainCaller {
    Harness::caller(user, ADMIN).with_actor(RequestActor::Human)
}

async fn entered_fact(h: &Harness, author: &UserId, product: &str, scope: FactScope) -> BrainFact {
    let mut fields = price(product, "emea", "100");
    fields.as_object_mut().expect("object").remove("subject");
    h.emit(&entered(author, kind(PRICING), product, fields, scope))
        .await;
    h.drain().await;
    h.only_fact(product).await
}

async fn keys(h: &Harness, fact: &BrainFact) -> Vec<String> {
    WorkingSetRepository::keys_for(&h.pg, &fact.id)
        .await
        .expect("keys")
}

fn forbidden<T: std::fmt::Debug>(result: &Result<T, BrainError>) -> bool {
    matches!(result, Err(BrainError::Forbidden { .. }))
}

fn not_found<T: std::fmt::Debug>(result: &Result<T, BrainError>) -> bool {
    matches!(result, Err(BrainError::NotFound(_)))
}

#[tokio::test]
async fn a_member_governor_moves_a_project_fact_and_its_working_set_follows() {
    let h = Harness::with("brain_rescope_move", Setup::confirming()).await;
    let author = h.user("author", &[]).await;
    let admin = h.user("admin", ADMIN).await;
    h.projects.hold(&author, HOME);
    h.projects.hold(&admin, HOME);
    let fact = entered_fact(&h, &author, "widget", FactScope::Project(HOME.to_owned())).await;
    assert!(keys(&h, &fact).await.contains(&format!("project:{HOME}")));

    let unprivileged = h
        .service
        .rescope(
            &Harness::caller(&author, &[]).with_actor(RequestActor::Human),
            &fact.id,
            FactScope::Org,
        )
        .await;
    assert!(
        forbidden(&unprivileged),
        "a member without the role governs nothing: {unprivileged:?}"
    );

    let revision = h
        .service
        .rescope(&governor(&admin), &fact.id, FactScope::Org)
        .await
        .expect("rescope");
    assert_eq!(revision.change, RevisionChange::Rescoped);
    assert_eq!(revision.revision, fact.revision + 1);
    assert_eq!(revision.actor.as_ref(), Some(&admin));
    let recorded = ScopeMove {
        from: Some(FactScope::Project(HOME.to_owned())),
        to: Some(FactScope::Org),
    };
    assert_eq!(revision.moved.as_ref(), Some(&recorded));
    let history = FactRevisionRepository::list_on(&h.pg, &fact.id)
        .await
        .expect("history");
    assert_eq!(
        history.last().and_then(|r| r.moved.as_ref()),
        Some(&recorded),
        "the stored revision names both scopes"
    );
    assert!(
        history[..history.len() - 1]
            .iter()
            .all(|r| r.moved.is_none()),
        "no other change records a move"
    );
    let moved = h.fact(&fact.id).await;
    assert_eq!(moved.scope, FactScope::Org);
    assert_eq!(moved.status, fact.status);
    assert_eq!(moved.statement, fact.statement);
    assert_eq!(moved.source, fact.source);
    let now = keys(&h, &fact).await;
    assert!(now.contains(&"org".to_owned()), "{now:?}");
    assert!(!now.contains(&format!("project:{HOME}")), "{now:?}");

    let again = h
        .service
        .rescope(&governor(&admin), &fact.id, FactScope::Org)
        .await;
    assert!(
        matches!(again, Err(BrainError::Conflict { .. })),
        "{again:?}"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_governor_outside_the_facts_project_cannot_see_it_to_move_it() {
    let h = Harness::with("brain_rescope_unseen", Setup::confirming()).await;
    let author = h.user("author", &[]).await;
    let outsider = h.user("outsider", ADMIN).await;
    h.projects.hold(&author, HOME);
    h.projects.hold(&outsider, ELSEWHERE);
    let fact = entered_fact(&h, &author, "widget", FactScope::Project(HOME.to_owned())).await;

    for target in [
        FactScope::Org,
        FactScope::Project(ELSEWHERE.to_owned()),
        FactScope::User(outsider.clone()),
    ] {
        let moved = h
            .service
            .rescope(&governor(&outsider), &fact.id, target.clone())
            .await;
        assert!(
            not_found(&moved),
            "an admin who is not a member moved it to {target:?}: {moved:?}"
        );
        let naming = h
            .service
            .rescope(
                &governor(&outsider).with_project(Some(HOME.to_owned())),
                &fact.id,
                target,
            )
            .await;
        assert!(
            not_found(&naming),
            "naming the project is not membership: {naming:?}"
        );
    }
    assert_eq!(h.fact(&fact.id).await.scope, fact.scope, "nothing moved");
    h.finish().await;
}

#[tokio::test]
async fn a_fact_moves_only_to_an_audience_the_caller_belongs_to_and_never_to_a_person() {
    let h = Harness::with("brain_rescope_target", Setup::confirming()).await;
    let author = h.user("author", &[]).await;
    let admin = h.user("admin", ADMIN).await;
    h.projects.hold(&author, HOME);
    h.projects.hold(&admin, HOME);
    let fact = entered_fact(&h, &author, "widget", FactScope::Project(HOME.to_owned())).await;

    for target in [
        FactScope::Project(ELSEWHERE.to_owned()),
        FactScope::Project(" ".to_owned()),
        FactScope::Group("leads".to_owned()),
        FactScope::User(admin.clone()),
        FactScope::User(author.clone()),
    ] {
        let moved = h
            .service
            .rescope(&governor(&admin), &fact.id, target.clone())
            .await;
        assert!(forbidden(&moved), "moved to {target:?}: {moved:?}");
    }
    assert_eq!(h.fact(&fact.id).await.scope, fact.scope, "nothing moved");
    assert_eq!(
        h.fact(&fact.id).await.revision,
        fact.revision,
        "a refused move writes no revision"
    );
    h.finish().await;
}

#[tokio::test]
async fn only_its_owner_moves_a_personal_fact_and_only_with_the_authority_to_enter_it_there() {
    let h = Harness::with("brain_rescope_personal", Setup::confirming()).await;
    let owner = h.user("owner", &[]).await;
    let admin = h.user("admin", ADMIN).await;
    let fact = entered_fact(&h, &owner, "widget", FactScope::User(owner.clone())).await;

    let by_admin = h
        .service
        .rescope(&governor(&admin), &fact.id, FactScope::Org)
        .await;
    assert!(
        not_found(&by_admin),
        "an admin does not see another user's personal fact: {by_admin:?}"
    );
    let unprivileged = h
        .service
        .rescope(
            &Harness::caller(&owner, &[]).with_actor(RequestActor::Human),
            &fact.id,
            FactScope::Org,
        )
        .await;
    assert!(
        forbidden(&unprivileged),
        "the owner may not enter an org fact without the role: {unprivileged:?}"
    );
    assert_eq!(h.fact(&fact.id).await.scope, fact.scope, "nothing moved");

    h.service
        .rescope(&governor(&owner), &fact.id, FactScope::Org)
        .await
        .expect("the owner holding the role publishes their own fact");
    assert_eq!(h.fact(&fact.id).await.scope, FactScope::Org);
    h.finish().await;
}

#[tokio::test]
async fn a_documents_fact_moved_to_org_stays_withheld_from_a_reader_who_cannot_read_the_document() {
    let h = Harness::with("brain_rescope_source", Setup::confirming()).await;
    let owner = h.user("owner", &[]).await;
    let colleague = h.user("colleague", &[]).await;
    let intern = h.user("intern", &[]).await;
    let folder = DocumentFolderId::generate();
    let doc = Landed::new().in_folder(folder.clone());
    h.model
        .push(serde_json::json!([price("widget", "emea", "900")]));
    h.emit(&doc.event(&owner)).await;
    h.drain().await;
    let fact = h.only_fact("widget").await;
    h.projects.grant(folder.as_str(), &owner);
    h.access.set(
        doc.document.as_str(),
        &intern,
        Access::Verdict(SourceVerdict::Hidden),
    );
    let reading = |user: &UserId| Harness::caller(user, &[]).with_actor(RequestActor::Human);
    assert!(
        not_found(&h.service.get(&reading(&colleague), &fact.id).await),
        "negative control: outside the folder nobody reads it"
    );

    h.service
        .rescope(&governor(&owner), &fact.id, FactScope::Org)
        .await
        .expect("a governor who reads the document moves its fact");

    assert!(
        h.service.get(&reading(&colleague), &fact.id).await.is_ok(),
        "a reader who can read the document sees the org fact"
    );
    let hidden = h.service.get(&reading(&intern), &fact.id).await;
    assert!(
        not_found(&hidden),
        "the source check outlives the move: {hidden:?}"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_disputed_or_retired_fact_is_not_moved() {
    let h = Harness::with("brain_rescope_status", Setup::confirming()).await;
    let author = h.user("author", &[]).await;
    let admin = h.user("admin", ADMIN).await;
    h.projects.hold(&author, HOME);
    h.projects.hold(&admin, HOME);
    let fact = entered_fact(&h, &author, "widget", FactScope::Project(HOME.to_owned())).await;

    h.service
        .dispute(
            &Harness::caller(&author, &[])
                .with_actor(RequestActor::Human)
                .with_project(Some(HOME.to_owned())),
            &fact.id,
            "the price is wrong",
        )
        .await
        .expect("dispute");
    let disputed = h.fact(&fact.id).await;
    assert_eq!(disputed.status, FactStatus::Disputed);
    let moved = h
        .service
        .rescope(&governor(&admin), &fact.id, FactScope::Org)
        .await;
    assert!(
        matches!(moved, Err(BrainError::Conflict { .. })),
        "a disputed fact left its disputer's project: {moved:?}"
    );
    let after = h.fact(&fact.id).await;
    assert_eq!(after.scope, fact.scope, "nothing moved");
    assert_eq!(after.revision, disputed.revision, "no revision written");

    let other = entered_fact(&h, &author, "gadget", FactScope::Project(HOME.to_owned())).await;
    h.service
        .retract(
            &governor(&admin).with_project(Some(HOME.to_owned())),
            &other.id,
            "entered by mistake",
        )
        .await
        .expect("retract");
    let moved = h
        .service
        .rescope(&governor(&admin), &other.id, FactScope::Org)
        .await;
    assert!(
        matches!(moved, Err(BrainError::Conflict { .. })),
        "a retired fact was moved: {moved:?}"
    );
    assert_eq!(h.fact(&other.id).await.scope, other.scope, "nothing moved");
    h.finish().await;
}

#[tokio::test]
async fn the_timeline_names_a_scope_only_to_a_reader_who_belongs_to_it() {
    let h = Harness::with("brain_rescope_timeline", Setup::confirming()).await;
    let author = h.user("author", &[]).await;
    let admin = h.user("admin", ADMIN).await;
    let stranger = h.user("stranger", &[]).await;
    h.projects.hold(&author, HOME);
    h.projects.hold(&admin, HOME);
    h.projects.hold(&stranger, ELSEWHERE);
    let fact = entered_fact(&h, &author, "widget", FactScope::Project(HOME.to_owned())).await;
    h.service
        .rescope(&governor(&admin), &fact.id, FactScope::Org)
        .await
        .expect("rescope");

    let reading = |user: &UserId| Harness::caller(user, &[]).with_actor(RequestActor::Human);
    let moved_for = |revisions: Vec<systemprompt_models::brain::FactRevision>| {
        revisions
            .into_iter()
            .find(|r| r.change == RevisionChange::Rescoped)
            .and_then(|r| r.moved)
            .expect("the rescoped revision says a move happened")
    };

    let member = moved_for(
        h.service
            .timeline(&reading(&author), &fact.id)
            .await
            .expect("a member reads the org fact's timeline"),
    );
    assert_eq!(member.from, Some(FactScope::Project(HOME.to_owned())));
    assert_eq!(member.to, Some(FactScope::Org));

    let outsider = moved_for(
        h.service
            .timeline(&reading(&stranger), &fact.id)
            .await
            .expect("any org reader reads the org fact's timeline"),
    );
    assert_eq!(
        outsider.from, None,
        "a reader outside the project learns no project key"
    );
    assert_eq!(outsider.to, Some(FactScope::Org));
    let naming = moved_for(
        h.service
            .timeline(
                &reading(&stranger).with_project(Some(HOME.to_owned())),
                &fact.id,
            )
            .await
            .expect("timeline"),
    );
    assert_eq!(naming.from, None, "naming the project is not membership");
    h.finish().await;
}
