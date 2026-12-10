//! The store and the change feed: which failures are not storage failures,
//! bursts of changes, and replies finished out of order.

use std::path::Path;
use std::time::Duration;

use systemprompt_engine::run::{EngineError, ErrorKind};
use systemprompt_engine::store::{Change, MessageId, SessionId, Store, now_ms};
use systemprompt_models::session::{
    AssistantMessage, FinishReason, Message, NewSession, Part, PartBody, Usage, UserMessage,
};

use super::helpers::drain;
use crate::support::Scripted;

const BURST: usize = 64;


fn seeded(store: &Store) -> SessionId {
    let project = store
        .ensure_project(Path::new("/work/demo"), "demo")
        .unwrap();
    store
        .create_session(NewSession::new(project.id, "/work/demo"))
        .unwrap()
        .id
}


#[tokio::test(flavor = "multi_thread")]
async fn a_broken_constraint_and_an_unknown_id_are_not_storage_failures() {
    let scripted = Scripted::start(Vec::new()).await;
    let store = scripted.engine.store();
    let project = store
        .ensure_project(Path::new("/work/demo"), "demo")
        .unwrap();
    let mut orphan = NewSession::new(project.id, "/work/demo");
    orphan.parent_id = Some(SessionId::mint(store.ids()));
    let constraint = EngineError::from(store.create_session(orphan).unwrap_err());
    let unknown = scripted
        .engine
        .fork(&SessionId::mint(store.ids()), None)
        .await
        .unwrap_err();
    assert_ne!(
        constraint.kind(),
        ErrorKind::Storage,
        "{}",
        constraint.describe()
    );
    assert_eq!(
        unknown.kind(),
        ErrorKind::NotFound,
        "{}",
        unknown.describe()
    );
    scripted.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_subscriber_receives_every_change_of_a_burst_in_commit_order() {
    let store = Store::new();
    let watched = seeded(&store);
    let other = seeded(&store);
    let mut feed = store.subscribe();
    let writer = {
        let (store, watched) = (store.clone(), watched.clone());
        tokio::task::spawn_blocking(move || {
            for index in 0..BURST {
                store
                    .set_title(&watched, &format!("title {index}"))
                    .unwrap();
                store.set_title(&other, "noise").unwrap();
            }
        })
    };
    let mut seen = Vec::new();
    while seen.len() < BURST {
        let change = tokio::time::timeout(Duration::from_secs(30), feed.recv())
            .await
            .expect("the feed went quiet")
            .expect("the feed fell behind or closed");
        if let Change::SessionUpdated(session) = change
            && session.id == watched
        {
            seen.push(session.title.clone());
        }
    }
    writer.await.unwrap();
    let expected: Vec<String> = (0..BURST).map(|index| format!("title {index}")).collect();
    assert_eq!(seen, expected);
}

#[test]
fn finishing_the_newest_reply_leaves_an_earlier_unfinished_reply_untouched() {
    let store = Store::new();
    let id = seeded(&store);
    let prompt = UserMessage::new(store.ids(), id.clone(), "build", "model-a");
    let prompt_id = prompt.id.clone();
    store.upsert_message(&prompt.into()).unwrap();
    let reply = || {
        AssistantMessage::new(
            store.ids(),
            id.clone(),
            prompt_id.clone(),
            "build",
            "model-a",
        )
    };
    let stale = reply();
    let stale_id = stale.id.clone();
    store.upsert_message(&stale.into()).unwrap();
    let mut newest = reply();
    store.upsert_message(&newest.clone().into()).unwrap();
    let mut feed = store.subscribe();

    newest.usage = Usage {
        input: 10,
        output: 4,
        reasoning: 2,
        cache_read: 3,
        cache_write: 1,
        cost_microdollars: None,
    };
    newest.finish = Some(FinishReason::Stop);
    newest.completed_at = Some(now_ms());
    store.upsert_message(&newest.clone().into()).unwrap();
    let late = PartBody::Text {
        text: "late text".to_owned(),
        synthetic: false,
    };
    store
        .upsert_part(&Part::new(store.ids(), id, newest.id.clone(), late))
        .unwrap();

    let read = |message: &MessageId| store.get_message(message).unwrap().unwrap();
    let Message::Assistant(open) = read(&stale_id) else {
        panic!("the stale reply changed role");
    };
    assert!(open.completed_at.is_none() && open.finish.is_none());
    assert_eq!(open.usage, Usage::default());
    assert!(store.parts(&stale_id).unwrap().is_empty());
    assert_eq!(read(&newest.id), Message::Assistant(newest.clone()));
    assert_eq!(store.parts(&newest.id).unwrap().len(), 1);
    let announced: Vec<MessageId> = drain(&mut feed)
        .into_iter()
        .filter_map(|change| match change {
            Change::MessageUpdated(message) => Some(message.id().clone()),
            _ => None,
        })
        .collect();
    assert_eq!(announced, [newest.id]);
}
