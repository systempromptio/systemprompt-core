use std::sync::Arc;

use systemprompt_brain::notice_visibility::FactNoticeVisibility;
use systemprompt_brain::service::FACT_SUBJECT;
use systemprompt_extension::brain::SourceVerdict;
use systemprompt_extension::{ResourceVisibility, Visibility};
use systemprompt_identifiers::{BrainFactId, DocumentFolderId, UserId};
use systemprompt_models::brain::FactScope;
use systemprompt_models::notifications::SubjectRef;

use crate::events::{Landed, entered, price};
use crate::fakes::Access;
use crate::harness::{Harness, Setup};
use crate::plane::{PRICING, apply_finance_for_its_lead_only, kind};

const SEEN: Visibility = Visibility::Visible {
    excerpt_allowed: true,
};

fn notice(id: &str) -> SubjectRef {
    SubjectRef::new(FACT_SUBJECT, id)
}

async fn verdicts(
    visibility: &FactNoticeVisibility,
    id: &str,
    readers: &[UserId],
) -> Vec<Visibility> {
    visibility
        .visible_many(&notice(id), readers)
        .await
        .expect("a fact notice check never errors")
}

#[tokio::test]
async fn a_personal_fact_notice_reaches_its_owner_and_no_stranger_or_admin() {
    let h = Harness::new("brain_notice_personal").await;
    let owner = h.user("owner", &[]).await;
    let stranger = h.user("stranger", &[]).await;
    let admin = h.user("admin", &["admin"]).await;
    let mut fields = price("acme", "emea", "1200");
    fields.as_object_mut().expect("object").remove("subject");
    h.emit(&entered(
        &owner,
        kind(PRICING),
        "acme",
        fields,
        FactScope::User(owner.clone()),
    ))
    .await;
    h.drain().await;
    let fact = h.only_fact("acme").await;
    let visibility = FactNoticeVisibility::new(Arc::new(h.service.clone()));

    assert_eq!(visibility.kinds(), [FACT_SUBJECT]);
    assert_eq!(
        verdicts(
            &visibility,
            fact.id.as_str(),
            &[owner.clone(), stranger.clone(), admin.clone()]
        )
        .await,
        vec![SEEN, Visibility::Hidden, Visibility::Hidden],
        "the owner sees the notice; a stranger and an admin outside the read surface do not"
    );
    assert_eq!(
        visibility
            .visible(&notice(fact.id.as_str()), &admin)
            .await
            .expect("check"),
        Visibility::Hidden
    );
    assert_eq!(
        verdicts(
            &visibility,
            BrainFactId::generate().as_str(),
            std::slice::from_ref(&owner)
        )
        .await,
        vec![Visibility::Hidden],
        "an unknown fact is seen by nobody"
    );
    assert_eq!(
        verdicts(&visibility, "not-a-fact-id", std::slice::from_ref(&owner)).await,
        vec![Visibility::Hidden],
        "an id that does not parse is seen by nobody"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_document_fact_notice_is_hidden_from_a_reader_whose_access_is_revoked_or_unknown() {
    let h = Harness::with("brain_notice_revoked", Setup::confirming()).await;
    let owner = h.user("owner", &[]).await;
    let reader = h.user("reader", &[]).await;
    let doc = Landed::new();
    h.model
        .push(serde_json::json!([price("widget", "emea", "900")]));
    h.emit(&doc.event(&owner)).await;
    h.drain().await;
    let id = h.fact_ids("widget").await.remove(0);
    let visibility = FactNoticeVisibility::new(Arc::new(h.service.clone()));

    assert_eq!(
        verdicts(&visibility, id.as_str(), &[owner.clone(), reader.clone()]).await,
        vec![SEEN, Visibility::Hidden],
        "negative control: the author of a folderless document sees its fact; another reader is outside the fact's user scope"
    );

    h.access.set(
        doc.document.as_str(),
        &owner,
        Access::Verdict(SourceVerdict::Hidden),
    );
    assert_eq!(
        verdicts(&visibility, id.as_str(), std::slice::from_ref(&owner)).await,
        vec![Visibility::Hidden],
        "a reader whose access to the source document is revoked gets no notice"
    );

    h.access.set(doc.document.as_str(), &owner, Access::Error);
    assert_eq!(
        verdicts(&visibility, id.as_str(), std::slice::from_ref(&owner)).await,
        vec![Visibility::Hidden],
        "a reader whose source check fails gets no notice"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_foldered_document_fact_notice_reaches_the_folders_members_and_no_one_else() {
    let h = Harness::with("brain_notice_folder", Setup::confirming()).await;
    apply_finance_for_its_lead_only(&h.pg).await;
    let author = h.user("author", &[]).await;
    let member = h.user("member", &[]).await;
    let stranger = h.user("stranger", &[]).await;
    let admin = h.user("admin", &["admin"]).await;
    let folder = DocumentFolderId::generate();
    let doc = Landed::new().in_folder(folder.clone());
    h.model
        .push(serde_json::json!([price("widget", "emea", "900")]));
    h.emit(&doc.event(&author)).await;
    h.drain().await;
    let id = h.fact_ids("widget").await.remove(0);
    h.projects.grant(folder.as_str(), &author);
    h.projects.grant(folder.as_str(), &member);
    let visibility = FactNoticeVisibility::new(Arc::new(h.service.clone()));

    assert_eq!(
        verdicts(
            &visibility,
            id.as_str(),
            &[
                stranger.clone(),
                author.clone(),
                admin.clone(),
                member.clone()
            ]
        )
        .await,
        vec![Visibility::Hidden, SEEN, Visibility::Hidden, SEEN],
        "the folder's author and member get the notice; a stranger and an admin outside the folder do not"
    );

    h.projects.fail(folder.as_str());
    assert_eq!(
        verdicts(&visibility, id.as_str(), &[author.clone(), member.clone()]).await,
        vec![Visibility::Hidden, Visibility::Hidden],
        "a failed membership check hides the notice from everyone"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_folderless_document_fact_notice_still_reaches_only_its_author() {
    let h = Harness::with("brain_notice_folderless", Setup::confirming()).await;
    let author = h.user("author", &[]).await;
    let reader = h.user("reader", &[]).await;
    let doc = Landed::new();
    h.model
        .push(serde_json::json!([price("widget", "emea", "900")]));
    h.emit(&doc.event(&author)).await;
    h.drain().await;
    let id = h.fact_ids("widget").await.remove(0);
    h.projects
        .grant(DocumentFolderId::generate().as_str(), &reader);
    let visibility = FactNoticeVisibility::new(Arc::new(h.service.clone()));

    assert_eq!(
        verdicts(&visibility, id.as_str(), &[author.clone(), reader.clone()]).await,
        vec![SEEN, Visibility::Hidden],
        "a folderless fact is its author's; membership of another folder adds nothing"
    );
    h.finish().await;
}
