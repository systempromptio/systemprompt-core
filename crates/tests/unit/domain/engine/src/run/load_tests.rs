//! A session the store holds as rows only is loaded from its record when it
//! is first used: the loader is awaited once, however many callers arrive
//! while it runs; a failed load keeps the session rows-only and fails the
//! call, and a later call loads it; a sub-task's session loads its root.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use std::path::Path;
use systemprompt_engine::run::{EngineError, ErrorKind, LoadFailed, SessionLoader};

use systemprompt_engine::store::{Change, Recorded, SessionId, Store};
use systemprompt_models::session::{MessagePage, NewSession, Part, PartBody, Session, UserMessage};

use crate::run::support::{Harness, NullGovernor, Scripted, harness};

fn session(store: &Store) -> Session {
    let project = store
        .ensure_project(Path::new("/work/demo"), "demo")
        .unwrap();
    store
        .create_session(NewSession::new(project.id, "/work/demo"))
        .unwrap()
}

fn user(store: &Store, session_id: &SessionId, text: &str) {
    let message = UserMessage::new(store.ids(), session_id.clone(), "build", "model-a");
    let id = message.id.clone();
    store.upsert_message(&message.into()).unwrap();
    let body = PartBody::Text {
        text: text.to_owned(),
        synthetic: false,
    };
    store
        .upsert_part(&Part::new(store.ids(), session_id.clone(), id, body))
        .unwrap();
}

struct Counting {
    calls: AtomicUsize,
    fail_first: AtomicBool,
    recorded: Vec<Recorded>,
}

#[async_trait::async_trait]
impl SessionLoader for Counting {
    async fn load(&self, _root: &SessionId) -> Result<Vec<Recorded>, LoadFailed> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(50)).await;
        if self.fail_first.swap(false, Ordering::SeqCst) {
            return Err("the record could not be reached".into());
        }
        Ok(self.recorded.clone())
    }
}

struct Indexed {
    harness: Harness,
    root: SessionId,
    child: SessionId,
    loader: Arc<Counting>,
}

fn rows(store: &Store, ids: &[&SessionId]) -> Vec<Change> {
    let first = store.get_session(ids[0]).unwrap().unwrap();
    let mut changes = vec![Change::ProjectUpdated(
        store.get_project(&first.project_id).unwrap().unwrap(),
    )];
    for id in ids {
        let row = store.get_session(id).unwrap().unwrap();
        changes.push(Change::SessionUpdated(Box::new(row)));
    }
    changes
}

fn baseline(store: &Store, ids: &[&SessionId]) -> Vec<Recorded> {
    let mut changes = rows(store, ids);
    for id in ids {
        for entry in store.messages(id, &MessagePage::all()).unwrap() {
            changes.push(Change::MessageUpdated(entry.message));
            changes.extend(entry.parts.into_iter().map(Change::PartUpdated));
        }
    }
    changes
        .into_iter()
        .enumerate()
        .map(|(index, change)| Recorded {
            change,
            baseline: index == 0,
        })
        .collect()
}

fn indexed(fail_first: bool) -> Indexed {
    let source = Store::new();
    let root = session(&source);
    user(&source, &root.id, "first prompt");
    let mut sub = NewSession::new(root.project_id.clone(), "/work/demo");
    sub.parent_id = Some(root.id.clone());
    let child = source.create_session(sub).unwrap();
    user(&source, &child.id, "sub-task");
    let harness = harness(Arc::new(NullGovernor), Arc::new(Scripted::with(Vec::new())));
    let store = harness.engine.store();
    store.restore(rows(&source, &[&root.id, &child.id]));
    store.mark_index_only(&root.id);
    let loader = Arc::new(Counting {
        calls: AtomicUsize::new(0),
        fail_first: AtomicBool::new(fail_first),
        recorded: baseline(&source, &[&root.id, &child.id]),
    });
    let set: Arc<dyn SessionLoader> = Arc::<Counting>::clone(&loader);
    harness.engine.set_loader(Some(set));
    Indexed {
        harness,
        root: root.id,
        child: child.id,
        loader,
    }
}

#[tokio::test]
async fn a_rows_only_session_is_listed_and_loaded_once_on_first_use() {
    let indexed = indexed(false);
    let engine = &indexed.harness.engine;
    let store = engine.store();
    assert!(store.get_session(&indexed.root).unwrap().is_some());
    assert!(
        store
            .messages(&indexed.root, &MessagePage::all())
            .unwrap()
            .is_empty()
    );

    let messages = engine.messages(&indexed.root).await.unwrap();
    assert_eq!(messages.len(), 1);
    assert!(!store.is_index_only(&indexed.root));
    engine.messages(&indexed.root).await.unwrap();
    assert_eq!(indexed.loader.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn callers_arriving_during_a_load_wait_for_it() {
    let indexed = indexed(false);
    let engine = &indexed.harness.engine;
    let (first, second, third) = tokio::join!(
        engine.messages(&indexed.root),
        engine.messages(&indexed.root),
        engine.messages(&indexed.child),
    );
    assert_eq!(first.unwrap().len(), 1);
    assert_eq!(second.unwrap().len(), 1);
    assert_eq!(third.unwrap().len(), 1);
    assert_eq!(indexed.loader.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_failed_load_fails_the_call_and_a_later_call_loads() {
    let indexed = indexed(true);
    let engine = &indexed.harness.engine;
    let failed = engine.messages(&indexed.root).await.unwrap_err();
    assert!(matches!(failed, EngineError::NotLoaded { ref id, .. } if id == &indexed.root));
    assert_eq!(failed.kind(), ErrorKind::Unavailable);
    assert!(engine.store().is_index_only(&indexed.root));

    let messages = engine.messages(&indexed.root).await.unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(indexed.loader.calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_sub_task_session_loads_its_root() {
    let indexed = indexed(false);
    let engine = &indexed.harness.engine;
    let messages = engine.messages(&indexed.child).await.unwrap();
    assert_eq!(messages.len(), 1);
    assert!(!engine.store().is_index_only(&indexed.root));
    assert_eq!(engine.messages(&indexed.root).await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_rows_only_session_with_no_loader_fails_to_load() {
    let indexed = indexed(false);
    let engine = &indexed.harness.engine;
    engine.set_loader(None);
    let failed = engine.messages(&indexed.root).await.unwrap_err();
    assert!(matches!(failed, EngineError::NotLoaded { .. }));
    assert_eq!(indexed.loader.calls.load(Ordering::SeqCst), 0);
}
