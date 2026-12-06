use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use systemprompt_brain::BrainError;
use systemprompt_brain::membership::{NAMED_LOOKUP_CONCURRENCY, ProjectAdmission};
use systemprompt_brain::models::FactFilter;
use systemprompt_brain::service::{BrainCaller, GraphQuery};
use systemprompt_extension::LateCell;
use systemprompt_extension::brain::{
    MemoryRecall, ProjectMembership, ProjectMembershipError, RecallConversation, RecallOutcome,
    RecallPrincipal, RecallRequest,
};
use systemprompt_governance::authz::SubjectSourceCell;
use systemprompt_identifiers::{BrainFactId, DocumentFolderId, UserId};
use systemprompt_models::auth::RequestActor;
use systemprompt_models::brain::{BrainFact, FactScope, RecallCtx, SubjectKey};
use systemprompt_models::origin::ClientKind;

use crate::events::{Landed, entered, price};
use crate::fakes::FakeProjects;
use crate::harness::{Harness, Setup};
use crate::plane::{PRICING, apply_finance_for_its_lead_only, kind};
use crate::recall_seed::refresh_working_set;

const NAMED: &str = "platform";

fn reader(user: &UserId, roles: &[&str], project: Option<&str>) -> BrainCaller {
    Harness::caller(user, roles)
        .with_actor(RequestActor::Human)
        .with_project(project.map(str::to_owned))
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

async fn graph_of(h: &Harness, caller: &BrainCaller, product: &str) -> String {
    let query = GraphQuery {
        subject: Some(SubjectKey::new("product", product)),
        kind: None,
        topic: None,
        depth: 1,
        limit: 50,
    };
    format!(
        "{:?}",
        h.service.graph(caller, &query).await.expect("graph")
    )
}

async fn disputes_of(h: &Harness, caller: &BrainCaller) -> String {
    format!(
        "{:?}",
        h.service
            .disputes(caller, None, None, 20)
            .await
            .expect("disputes")
    )
}

async fn named_fact(h: &Harness, author: &UserId, admin: &UserId, product: &str) -> BrainFact {
    let mut fields = price(product, "emea", "100");
    fields.as_object_mut().expect("object").remove("subject");
    h.emit(&entered(
        author,
        kind(PRICING),
        product,
        fields,
        FactScope::Project(NAMED.to_owned()),
    ))
    .await;
    h.drain().await;
    let fact = h.only_fact(product).await;
    h.service
        .confirm(&Harness::caller(admin, &["admin"]), &fact.id)
        .await
        .expect("an admin confirms the project fact");
    refresh_working_set(h).await;
    fact
}

#[tokio::test]
async fn a_folders_members_read_its_facts_and_a_stranger_naming_it_reads_as_naming_none() {
    let h = Harness::with("brain_project_folder", Setup::confirming()).await;
    apply_finance_for_its_lead_only(&h.pg).await;
    let owner = h.user("owner", &[]).await;
    let member = h.user("member", &[]).await;
    let stranger = h.user("stranger", &[]).await;
    let admin = h.user("admin", &["admin"]).await;
    let folder = DocumentFolderId::generate();
    let doc = Landed::new().in_folder(folder.clone());
    h.model
        .push(serde_json::json!([price("widget", "emea", "900")]));
    h.emit(&doc.event(&owner)).await;
    h.drain().await;
    let id = h.fact_ids("widget").await.remove(0);
    h.projects.grant(folder.as_str(), &owner);
    h.projects.grant(folder.as_str(), &member);
    let key = Some(folder.as_str());

    for user in [&owner, &member] {
        let caller = reader(user, &[], key);
        assert!(
            listed(&h, &caller).await.contains(&id),
            "a member of the folder lists its fact"
        );
        assert!(h.service.get(&caller, &id).await.is_ok());
        let ctx = RecallCtx::new(user.clone(), RequestActor::Human, Utc::now());
        let why = h.service.why(&caller, &id, &ctx).await.expect("why");
        assert_eq!(why.fact.id, id);
    }

    for (user, roles) in [(&stranger, &[][..]), (&admin, &["admin"][..])] {
        let named = reader(user, roles, key);
        let none = reader(user, roles, None);
        let named_list = listed(&h, &named).await;
        assert!(
            !named_list.contains(&id),
            "a non-member naming the folder lists none of its facts"
        );
        assert_eq!(named_list, listed(&h, &none).await);
        let read = h.service.get(&named, &id).await;
        assert!(matches!(read, Err(BrainError::NotFound(_))), "{read:?}");
        let ctx = RecallCtx::new(user.clone(), RequestActor::Human, Utc::now())
            .with_project(folder.as_str().to_owned());
        let why = h.service.why(&none, &id, &ctx).await;
        assert!(
            matches!(why, Err(BrainError::NotFound(_))),
            "a project named only on the context admits nothing: {why:?}"
        );
        assert_eq!(
            graph_of(&h, &named, "widget").await,
            graph_of(&h, &none, "widget").await
        );
        assert_eq!(disputes_of(&h, &named).await, disputes_of(&h, &none).await);
    }
    h.finish().await;
}

#[tokio::test]
async fn a_named_project_fact_reaches_only_holders_of_the_project_subject() {
    let h = Harness::new("brain_project_named").await;
    apply_finance_for_its_lead_only(&h.pg).await;
    let author = h.user("author", &[]).await;
    let holder = h.user("holder", &[]).await;
    let stranger = h.user("stranger", &[]).await;
    let admin = h.user("admin", &["admin"]).await;
    let fact = named_fact(&h, &author, &admin, "gizmo").await;
    h.projects.hold(&holder, NAMED);

    assert!(
        listed(&h, &reader(&holder, &[], Some(NAMED)))
            .await
            .contains(&fact.id),
        "a holder of the project subject lists the fact"
    );
    for (user, roles) in [
        (&author, &[][..]),
        (&stranger, &[][..]),
        (&admin, &["admin"][..]),
    ] {
        let named = reader(user, roles, Some(NAMED));
        assert!(
            !listed(&h, &named).await.contains(&fact.id),
            "naming a project the caller does not hold lists none of its facts"
        );
        let read = h.service.get(&named, &fact.id).await;
        assert!(matches!(read, Err(BrainError::NotFound(_))), "{read:?}");
    }
    h.finish().await;
}

#[tokio::test]
async fn a_recall_naming_a_project_the_principal_is_not_in_answers_as_naming_none() {
    let h = Harness::new("brain_project_recall").await;
    apply_finance_for_its_lead_only(&h.pg).await;
    let author = h.user("author", &[]).await;
    let member = h.user("member", &[]).await;
    let stranger = h.user("stranger", &[]).await;
    let admin = h.user("admin", &["admin"]).await;
    let fact = named_fact(&h, &author, &admin, "gizmo").await;
    h.projects.hold(&member, NAMED);
    let recall = h.recall();
    let as_of = Some(Utc::now());
    let request = |user: &UserId, project: Option<&str>| {
        let principal = RecallPrincipal {
            user_id: user.clone(),
            client: ClientKind::Other,
            actor: RequestActor::Human,
            project: project.map(str::to_owned),
            client_id: None,
        };
        RecallRequest::new(principal, RecallConversation::default())
            .with_subject_hints("gizmo")
            .with_deadline(Duration::from_secs(5))
            .with_as_of(as_of)
    };

    let outcome = recall
        .recall(&request(&member, Some(NAMED)))
        .await
        .expect("member recall");
    let RecallOutcome::Injected(block) = outcome else {
        panic!("a member's recall injects the project fact: {outcome:?}");
    };
    assert!(block.facts.iter().any(|injected| injected.id == fact.id));

    let named = recall
        .recall(&request(&stranger, Some(NAMED)))
        .await
        .expect("stranger recall");
    let none = recall
        .recall(&request(&stranger, None))
        .await
        .expect("stranger recall");
    assert_eq!(
        named, none,
        "naming a project the principal is not in changes nothing"
    );
    assert!(
        !matches!(&named, RecallOutcome::Injected(block)
            if block.facts.iter().any(|injected| injected.id == fact.id)),
        "{named:?}"
    );
    h.finish().await;
}

struct Answering(Vec<bool>);

#[async_trait]
impl ProjectMembership for Answering {
    async fn members(
        &self,
        _project: &str,
        _readers: &[UserId],
        _actor: &RequestActor,
    ) -> Result<Vec<bool>, ProjectMembershipError> {
        Ok(self.0.clone())
    }
}

struct Slow;

#[async_trait]
impl ProjectMembership for Slow {
    async fn members(
        &self,
        _project: &str,
        readers: &[UserId],
        _actor: &RequestActor,
    ) -> Result<Vec<bool>, ProjectMembershipError> {
        tokio::time::sleep(Duration::from_secs(5)).await;
        Ok(vec![true; readers.len()])
    }
}

fn over(membership: impl ProjectMembership + 'static, timeout: Duration) -> ProjectAdmission {
    let membership: Arc<dyn ProjectMembership> = Arc::new(membership);
    ProjectAdmission::new(Some(membership), None, timeout)
}

#[tokio::test]
async fn project_membership_fails_closed_and_keeps_reader_order() {
    let folder = DocumentFolderId::generate();
    let readers = [UserId::generate(), UserId::generate()];
    let human = RequestActor::Human;
    let nobody = [false, false];

    assert_eq!(
        ProjectAdmission::default()
            .members(folder.as_str(), &readers, &human)
            .await,
        nobody,
        "no seam, no member"
    );
    assert_eq!(
        over(Answering(vec![true]), Duration::from_secs(5))
            .members(folder.as_str(), &readers, &human)
            .await,
        nobody,
        "a short answer makes nobody a member"
    );
    assert_eq!(
        over(Slow, Duration::from_millis(20))
            .members(folder.as_str(), &readers, &human)
            .await,
        nobody,
        "a timed-out check makes nobody a member"
    );
    let (unbound, _binder) = SubjectSourceCell::unbound();
    assert_eq!(
        ProjectAdmission::new(None, Some(unbound), Duration::from_secs(5))
            .members(NAMED, &readers, &human)
            .await,
        nobody,
        "an unbound subject cell makes nobody a member of a named project"
    );

    let projects = Arc::new(FakeProjects::default());
    projects.grant(folder.as_str(), &readers[1]);
    projects.hold(&readers[0], NAMED);
    let admission = projects.admission();
    assert_eq!(
        admission.members(folder.as_str(), &readers, &human).await,
        [false, true],
        "the answers keep reader order"
    );
    assert_eq!(
        admission.members(NAMED, &readers, &human).await,
        [true, false]
    );
    assert_eq!(
        admission
            .members(DocumentFolderId::generate().as_str(), &readers, &human)
            .await,
        nobody,
        "an unknown folder has no members"
    );
    assert_eq!(
        admission.members("", &readers, &human).await,
        nobody,
        "a malformed key has no members"
    );
    assert_eq!(
        admission
            .admit(&readers[0], &human, Some(NAMED.to_owned()))
            .await,
        Some(NAMED.to_owned())
    );
    assert_eq!(
        admission
            .admit(&readers[1], &human, Some(NAMED.to_owned()))
            .await,
        None,
        "a non-member's named project becomes none"
    );
    projects.fail(folder.as_str());
    assert_eq!(
        admission.members(folder.as_str(), &readers, &human).await,
        nobody,
        "a failed check makes nobody a member"
    );
}

#[tokio::test]
async fn a_folder_shaped_key_admits_through_the_folder_or_the_project_subject() {
    let key = DocumentFolderId::generate();
    let readers = [UserId::generate(), UserId::generate(), UserId::generate()];
    let human = RequestActor::Human;
    let projects = Arc::new(FakeProjects::default());
    projects.grant(key.as_str(), &readers[0]);
    projects.hold(&readers[1], key.as_str());
    let admission = projects.admission();

    assert_eq!(
        admission.members(key.as_str(), &readers, &human).await,
        [true, true, false],
        "a folder grant or a held project subject each suffices"
    );
    assert_eq!(
        admission
            .admit(&readers[1], &human, Some(key.as_str().to_owned()))
            .await,
        Some(key.as_str().to_owned()),
        "a folder-shaped key held on the subject dimension and not a folder is admitted"
    );
    projects.fail(key.as_str());
    assert_eq!(
        admission.members(key.as_str(), &readers, &human).await,
        [false, true, false],
        "a failed folder check leaves the subject answer standing"
    );
}

#[tokio::test]
async fn named_lookups_past_the_concurrency_cap_keep_reader_order() {
    let readers: Vec<UserId> = (0..3 * NAMED_LOOKUP_CONCURRENCY)
        .map(|_| UserId::generate())
        .collect();
    let projects = Arc::new(FakeProjects::default());
    for reader in readers.iter().step_by(3) {
        projects.hold(reader, NAMED);
    }
    let expected: Vec<bool> = (0..readers.len()).map(|index| index % 3 == 0).collect();
    assert_eq!(
        projects
            .admission()
            .members(NAMED, &readers, &RequestActor::Human)
            .await,
        expected
    );
}

#[tokio::test]
async fn a_non_members_named_folder_changes_nothing_in_disputes_or_governance() {
    let h = Harness::with("brain_project_governance", Setup::confirming()).await;
    apply_finance_for_its_lead_only(&h.pg).await;
    let owner = h.user("owner", &[]).await;
    let stranger = h.user("stranger", &[]).await;
    let folder = DocumentFolderId::generate();
    let doc = Landed::new().in_folder(folder.clone());
    h.model
        .push(serde_json::json!([price("widget", "emea", "900")]));
    h.emit(&doc.event(&owner)).await;
    h.drain().await;
    let id = h.fact_ids("widget").await.remove(0);
    h.projects.grant(folder.as_str(), &owner);

    for caller in [
        reader(&stranger, &[], Some(folder.as_str())),
        reader(&stranger, &[], None),
    ] {
        let disputed = h.service.dispute(&caller, &id, "wrong price").await;
        assert!(
            matches!(disputed, Err(BrainError::NotFound(_))),
            "{disputed:?}"
        );
        let erased = h.service.erase(&caller, &id).await;
        assert!(
            matches!(erased, Err(BrainError::NotFound(_))),
            "a non-member's governance refusal does not reveal the fact: {erased:?}"
        );
    }
    h.finish().await;
}
