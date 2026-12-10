//! A device lists its earlier sessions at start from its instance's index:
//! the rows are restored, each root gets the record file a later attach
//! reuses, and its content is loaded from the record, then the journal's
//! unacknowledged tail, when it is first used. An index that cannot be read
//! leaves the device empty and running.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use serde_json::json;
use systemprompt_engine::run::publish::{DynIngest, Ingest, IngestError, Journal};
use systemprompt_engine::store::{Change, SessionId, Store};
use systemprompt_harness::device_sessions::{DeviceSessions, LocalSession};
use systemprompt_identifiers::{AgentName, ContextId, DeviceId};
use systemprompt_models::agui::{AgUiEvent, CustomPayload};
use systemprompt_models::session::{MessagePage, NewSession, Part, PartBody, UserMessage};
use systemprompt_models::sessions::{
    DeviceEngineIndex, DeviceEngineSession, EngineChangedPayload, EngineChanges, ExecutionMode,
    PublishAck, PublishBatch, TurnIndex,
};
use systemprompt_traits::CancellationToken;

use super::hub_tests::{EmptyQueue, parts};

fn prompt(store: &Store, session: &SessionId, text: &str) -> Vec<Change> {
    let message = UserMessage::new(store.ids(), session.clone(), "build", "model-a");
    let id = message.id.clone();
    let message = message.into();
    store.upsert_message(&message).unwrap();
    let body = PartBody::Text {
        text: text.to_owned(),
        synthetic: false,
    };
    let part = Part::new(store.ids(), session.clone(), id, body);
    store.upsert_part(&part).unwrap();
    vec![Change::MessageUpdated(message), Change::PartUpdated(part)]
}

fn payloads(changes: &[Change], baseline: bool) -> Vec<EngineChangedPayload> {
    changes
        .iter()
        .enumerate()
        .map(|(index, change)| EngineChangedPayload {
            change: Some(serde_json::to_value(change).unwrap()),
            baseline: baseline && index == 0,
        })
        .collect()
}

fn changed_event(payload: &EngineChangedPayload) -> AgUiEvent {
    let generic = serde_json::from_value(json!({"name": "engine_changed", "value": payload}));
    AgUiEvent::Custom {
        timestamp: Utc::now(),
        payload: Box::new(CustomPayload::Generic(generic.unwrap())),
    }
}

struct Recorded {
    context_id: ContextId,
    root: SessionId,
    rows: Vec<Change>,
    baseline: Vec<Change>,
    tail: Vec<Change>,
}

fn recorded(project: &Path) -> Recorded {
    let source = Store::new();
    let made = source.ensure_project(project, "project").unwrap();
    let root = source
        .create_session(NewSession::new(made.id.clone(), project))
        .unwrap();
    let mut sub = NewSession::new(made.id.clone(), project);
    sub.parent_id = Some(root.id.clone());
    let child = source.create_session(sub).unwrap();
    let first = prompt(&source, &root.id, "first prompt");
    let tail = prompt(&source, &root.id, "kept only in the journal");
    let row =
        |id: &SessionId| Change::SessionUpdated(Box::new(source.get_session(id).unwrap().unwrap()));
    let rows = vec![Change::ProjectUpdated(made), row(&root.id), row(&child.id)];
    let mut baseline = rows.clone();
    baseline.extend(first);
    Recorded {
        context_id: ContextId::generate(),
        root: root.id,
        rows,
        baseline,
        tail,
    }
}

struct IndexIngest {
    index: Option<DeviceEngineIndex>,
    changes: Vec<EngineChangedPayload>,
    reads: AtomicUsize,
    published: Mutex<Vec<PublishBatch>>,
}

#[async_trait::async_trait]
impl Ingest for IndexIngest {
    async fn publish(
        &self,
        _context_id: &ContextId,
        batch: &PublishBatch,
    ) -> Result<PublishAck, IngestError> {
        self.published.lock().unwrap().push(batch.clone());
        Ok(PublishAck {
            acknowledged: batch.events.last().map(|event| event.seq),
        })
    }

    async fn engine_changes(&self, _context_id: &ContextId) -> Result<EngineChanges, IngestError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(EngineChanges {
            changes: self.changes.clone(),
        })
    }

    async fn engine_index(&self) -> Result<DeviceEngineIndex, IngestError> {
        self.index.clone().ok_or_else(|| IngestError::Unreachable {
            source: "the instance is down".into(),
        })
    }
}

#[tokio::test]
async fn earlier_sessions_are_listed_at_start_and_loaded_with_the_journal_tail() {
    let root = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let parts = parts(root.path(), &cancel);
    let engine = parts.engine.clone();
    let project = root.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let record = recorded(&project);
    let journal_dir = root.path().join("device-sessions").join("journal");
    let mut journal = Journal::open(&journal_dir, record.context_id.clone())
        .await
        .unwrap();
    for payload in payloads(&record.tail, false) {
        journal
            .append(TurnIndex(1), changed_event(&payload))
            .await
            .unwrap();
    }
    drop(journal);
    let ingest = Arc::new(IndexIngest {
        index: Some(DeviceEngineIndex {
            sessions: vec![DeviceEngineSession {
                context_id: record.context_id.clone(),
                changes: payloads(&record.rows, false),
            }],
        }),
        changes: payloads(&record.baseline, true),
        reads: AtomicUsize::new(0),
        published: Mutex::new(Vec::new()),
    });
    let reader: DynIngest = Arc::<IndexIngest>::clone(&ingest);
    let sessions = DeviceSessions::over(
        parts,
        true,
        reader,
        Arc::new(EmptyQueue),
        DeviceId::try_new("device-1").expect("device id"),
    )
    .await
    .unwrap()
    .expect("admitted");

    let store = engine.store();
    assert!(store.is_index_only(&record.root));
    let listed = engine.list(&project).await.unwrap();
    assert!(
        listed.iter().any(|session| session.id == record.root),
        "{listed:?}"
    );
    assert_eq!(store.child_sessions(&record.root).unwrap().len(), 1);
    let file = root
        .path()
        .join("device-sessions")
        .join("records")
        .join(format!("{}.context", record.root.as_str()));
    assert_eq!(
        std::fs::read_to_string(file).unwrap(),
        record.context_id.as_str()
    );
    assert!(
        store
            .messages(&record.root, &MessagePage::all())
            .unwrap()
            .is_empty()
    );
    assert_eq!(ingest.reads.load(Ordering::SeqCst), 0);

    let messages = engine.messages(&record.root).await.unwrap();
    assert_eq!(messages.len(), 2, "the record's prompt and the journal's");
    assert_eq!(ingest.reads.load(Ordering::SeqCst), 1);

    let publishing = sessions
        .attach(LocalSession {
            session_id: record.root.clone(),
            directory: project,
            mode: ExecutionMode::Unrestricted,
            agent: AgentName::new("developer"),
        })
        .await
        .unwrap();
    assert_eq!(publishing.context_id(), &record.context_id);
    let carried = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let turns: Vec<TurnIndex> = ingest
                .published
                .lock()
                .unwrap()
                .iter()
                .flat_map(|batch| batch.events.iter().map(|event| event.turn))
                .collect();
            if turns.contains(&TurnIndex(2)) {
                return turns;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the attach's baseline is journaled at the session's own turn");
    assert!(!carried.contains(&TurnIndex(0)), "{carried:?}");
    assert_eq!(ingest.reads.load(Ordering::SeqCst), 1);
    cancel.cancel();
}

#[tokio::test]
async fn an_unreadable_index_starts_empty() {
    let root = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let parts = parts(root.path(), &cancel);
    let engine = parts.engine.clone();
    let ingest: DynIngest = Arc::new(IndexIngest {
        index: None,
        changes: Vec::new(),
        reads: AtomicUsize::new(0),
        published: Mutex::new(Vec::new()),
    });
    let sessions = DeviceSessions::over(
        parts,
        true,
        ingest,
        Arc::new(EmptyQueue),
        DeviceId::try_new("device-1").expect("device id"),
    )
    .await
    .unwrap();
    assert!(sessions.is_some());
    assert!(engine.store().list_projects().unwrap().is_empty());
    cancel.cancel();
}
