//! A landed revision's `document.revision.created` event names the mentions
//! it adds over its parent, and none it already held.

use systemprompt_files::documents::events::live_topic;
use systemprompt_files::documents::model::Media;
use systemprompt_files::documents::revision::CommitBody;
use systemprompt_files::documents::service::{
    CommentPolicy, CommitOutcome, CommitRequest, ImportRequest,
};
use systemprompt_identifiers::{DocumentId, DocumentRevisionId, UserId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{
    DocumentFormat, DocumentRevisionCreatedEvent, MentionSubject,
};

use crate::documents_service_fixture::{
    GroupSource, Harness, allow, api_author, harness, person, trace, unique,
};

async fn import(
    h: &Harness,
    who: &AuthenticatedUser,
    text: &str,
) -> (DocumentId, DocumentRevisionId) {
    let (document, revision) = h
        .service
        .import(
            who,
            ImportRequest {
                folder: None,
                name: unique("mentions"),
                format: Some(DocumentFormat::Markdown),
                mime_type: None,
                bytes: text.as_bytes().to_vec(),
                author: api_author(),
                message: None,
            },
            &trace(),
        )
        .await
        .expect("import markdown");
    (document.id, revision.id)
}

async fn commit(
    h: &Harness,
    who: &AuthenticatedUser,
    document: &DocumentId,
    base: &DocumentRevisionId,
    text: &str,
) -> DocumentRevisionId {
    let request = CommitRequest {
        document_id: document.clone(),
        base_revision: Some(base.clone()),
        body: CommitBody::Bytes(text.as_bytes().to_vec()),
        author: api_author(),
        message: None,
        lock_holder: None,
        comments: CommentPolicy::default(),
        op_id: None,
        media: Media::new(),
    };
    match h
        .service
        .commit(who, request, &trace())
        .await
        .expect("commit")
    {
        CommitOutcome::Committed(landed) | CommitOutcome::Merged(landed) => landed.revision.id,
        CommitOutcome::Conflict { .. } => panic!("the commit conflicted"),
    }
}

fn created(
    topic: &mut tokio::sync::broadcast::Receiver<systemprompt_events::TopicEvent>,
) -> Vec<DocumentRevisionCreatedEvent> {
    let mut out = Vec::new();
    while let Ok(event) = topic.try_recv() {
        if event.name == DocumentRevisionCreatedEvent::NAME {
            out.push(serde_json::from_value(event.value).expect("revision created payload"));
        }
    }
    out
}

#[tokio::test]
async fn a_landed_revision_names_only_the_mentions_it_adds() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("mentions-owner");
    let ada = UserId::new(unique("ada"));
    let (document, first) = import(&h, &owner, "Intro\n").await;
    let mut topic = h.broadcasters.topics.subscribe(&live_topic(&document));

    let text = format!("Intro [@Ada](mention:user:{})\n", ada.as_str());
    let second = commit(&h, &owner, &document, &first, &text).await;
    let events = created(&mut topic);
    assert_eq!(events.len(), 1, "one event per landed revision");
    assert_eq!(events[0].revision_id, second);
    assert_eq!(events[0].new_mentions.len(), 1);
    assert_eq!(
        events[0].new_mentions[0].subject,
        MentionSubject::User { user_id: ada }
    );
    assert_eq!(events[0].new_mentions[0].text, "@Ada");

    let again = format!("{text}More text\n");
    let third = commit(&h, &owner, &document, &second, &again).await;
    let events = created(&mut topic);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].revision_id, third);
    assert!(
        events[0].new_mentions.is_empty(),
        "a mention the parent held is not new"
    );
}
