//! A host's session is published only when the instance admits device
//! sessions: not admitted, nothing is started, journaled or sent; admitted,
//! an attached session's first upload opens its record with this device,
//! its local mode and its agent, followed by a baseline of the engine's
//! session, and a recorded change, a sub-task session's included, is
//! journaled before what is projected from it.

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use systemprompt_device::accounts::{
    Accounts, AccountsConfig, Browser, BrowserError, FileAccountStore,
};
use systemprompt_device::client::HttpClient;
use systemprompt_device::control::{ControlLinkError, ControlSource};
use systemprompt_device::protocol::ids::InstallId;
use systemprompt_engine::config::{Layout, Paths};
use systemprompt_engine::llm::HttpTransport;
use systemprompt_engine::mcp::ClientInfo;
use systemprompt_engine::run::publish::{DynIngest, Ingest, IngestError};
use systemprompt_engine::run::{Engine, EngineOptions, ExtensionSet, Governor};
use systemprompt_engine::store::Store;
use systemprompt_harness::device_sessions::{DeviceSessions, DeviceSessionsParts, LocalSession};
use systemprompt_harness::governance::Governance;
use systemprompt_identifiers::{AgentName, ContextId, DeviceId, HostId};
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::session::{NewSession, Todo, TodoPriority, TodoStatus};
use systemprompt_models::sessions::{
    ControlBatch, ExecutionMode, PublishAck, PublishBatch, SessionCursor,
};
use systemprompt_traits::CancellationToken;
use url::Url;

#[derive(Debug)]
struct NoBrowser;

impl Browser for NoBrowser {
    fn open(&self, _url: &Url) -> Result<(), BrowserError> {
        Ok(())
    }
}

#[derive(Default)]
struct RecordingIngest(Mutex<Vec<PublishBatch>>);

#[async_trait::async_trait]
impl Ingest for RecordingIngest {
    async fn publish(
        &self,
        _context_id: &ContextId,
        batch: &PublishBatch,
    ) -> Result<PublishAck, IngestError> {
        self.0.lock().unwrap().push(batch.clone());
        Ok(PublishAck {
            acknowledged: batch.events.last().map(|event| event.seq),
        })
    }
}

pub(super) struct EmptyQueue;

#[async_trait::async_trait]
impl ControlSource for EmptyQueue {
    async fn read(&self, _after: Option<u64>) -> Result<ControlBatch, ControlLinkError> {
        Ok(ControlBatch {
            commands: Vec::new(),
        })
    }

    async fn acknowledge(&self, _through: u64) -> Result<(), ControlLinkError> {
        Ok(())
    }
}

pub(super) fn parts(root: &Path, cancel: &CancellationToken) -> DeviceSessionsParts {
    let http = HttpClient::new(
        "harness-tests/0",
        systemprompt_identifiers::HostId::new("harness"),
    )
    .unwrap();
    let accounts = Accounts::open(AccountsConfig {
        http,
        sealer: Arc::new(systemprompt_device::secure::MemorySealer::for_tests()),
        store: Arc::new(FileAccountStore::new(root.join("accounts.json"))),
        product: "Harness Tests".to_owned(),
        install_id: InstallId::new("install-1"),
        browser: Arc::new(NoBrowser),
        device_name: "Harness Tests on WS-1".to_owned(),
    })
    .unwrap();
    let governor: Arc<dyn Governor> = Governance::new(cancel, HostId::new("harness"));
    let engine = Engine::new(EngineOptions {
        paths: Paths {
            home: root.join("home"),
            data: root.join("data"),
            config: root.join("config"),
            cache: root.join("cache"),
            state: root.join("state"),
            tmp: root.join("tmp"),
        },
        layout: Layout::new(".harness", "harness.json"),
        store: Store::new(),
        governor,
        transport: Arc::new(HttpTransport::new().unwrap()),
        client_info: ClientInfo::new("harness-test", "0"),
        search_path: Some(OsString::new()),
        path_ext: None,
        extensions: ExtensionSet::default(),
        lsp_client_name: None,
    })
    .unwrap();
    DeviceSessionsParts {
        engine,
        accounts,
        dir: root.join("device-sessions"),
        cancel: cancel.clone(),
    }
}

#[tokio::test]
async fn nothing_is_published_when_the_instance_does_not_admit_device_sessions() {
    let root = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let ingest = Arc::new(RecordingIngest::default());
    let published: DynIngest = Arc::<RecordingIngest>::clone(&ingest);
    let sessions = DeviceSessions::over(
        parts(root.path(), &cancel),
        false,
        published,
        Arc::new(EmptyQueue),
        DeviceId::try_new("device-1").expect("device id"),
    )
    .await
    .unwrap();
    assert!(sessions.is_none());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(ingest.0.lock().unwrap().is_empty());
    assert!(
        !root.path().join("device-sessions").exists(),
        "no journal or cursor is written"
    );
    cancel.cancel();
}

#[tokio::test]
async fn an_admitted_session_opens_its_record_first() {
    let root = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let parts = parts(root.path(), &cancel);
    let engine = parts.engine.clone();
    let ingest = Arc::new(RecordingIngest::default());
    let published: DynIngest = Arc::<RecordingIngest>::clone(&ingest);
    let sessions = DeviceSessions::over(
        parts,
        true,
        published,
        Arc::new(EmptyQueue),
        DeviceId::try_new("device-1").expect("device id"),
    )
    .await
    .unwrap()
    .expect("admitted");
    let project = root.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let session = engine.create(&project).await.unwrap();
    let publishing = sessions
        .attach(LocalSession {
            session_id: session.id.clone(),
            directory: project,
            mode: ExecutionMode::Unrestricted,
            agent: AgentName::new("developer"),
        })
        .await
        .unwrap();
    let first = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(batch) = ingest.0.lock().unwrap().first().cloned() {
                return batch;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the opening is uploaded");
    let opened = &first.events[0];
    assert_eq!(opened.seq, SessionCursor(0));
    let AgUiEvent::Custom { payload, .. } = &opened.event else {
        panic!(
            "the first event is the session's opening: {:?}",
            opened.event
        );
    };
    let text = serde_json::to_string(payload).unwrap();
    assert!(
        text.contains("session_opened") && text.contains("device-1"),
        "{text}"
    );
    assert!(!publishing.context_id().as_str().is_empty());
    cancel.cancel();
}

fn custom_of(event: &AgUiEvent) -> Option<serde_json::Value> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    serde_json::to_value(payload).ok()
}

#[tokio::test]
async fn a_baseline_follows_the_opening_and_a_change_precedes_its_projection() {
    let root = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let parts = parts(root.path(), &cancel);
    let engine = parts.engine.clone();
    let ingest = Arc::new(RecordingIngest::default());
    let published: DynIngest = Arc::<RecordingIngest>::clone(&ingest);
    let sessions = DeviceSessions::over(
        parts,
        true,
        published,
        Arc::new(EmptyQueue),
        DeviceId::try_new("device-1").expect("device id"),
    )
    .await
    .unwrap()
    .expect("admitted");
    let project = root.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let session = engine.create(&project).await.unwrap();
    let _publishing = sessions
        .attach(LocalSession {
            session_id: session.id.clone(),
            directory: project,
            mode: ExecutionMode::Unrestricted,
            agent: AgentName::new("developer"),
        })
        .await
        .unwrap();
    let todos = vec![Todo {
        content: "write the record".into(),
        status: TodoStatus::Pending,
        priority: TodoPriority::High,
    }];
    let written = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let customs: Vec<serde_json::Value> = ingest
                .0
                .lock()
                .unwrap()
                .iter()
                .flat_map(|batch| batch.events.iter())
                .filter_map(|event| custom_of(&event.event))
                .collect();
            let baselined = customs.iter().any(|custom| {
                custom["name"] == "engine_changed" && custom["value"]["baseline"] == true
            });
            if baselined && engine.store().todos(&session.id).unwrap().is_empty() {
                let mut sub = NewSession::new(session.project_id.clone(), &session.directory);
                sub.parent_id = Some(session.id.clone());
                let child = engine.store().create_session(sub).unwrap();
                engine.store().replace_todos(&child.id, &todos).unwrap();
                engine.store().replace_todos(&session.id, &todos).unwrap();
            }
            if customs
                .iter()
                .any(|custom| custom["name"] == "todos_updated")
            {
                return customs;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the baseline and the todos are uploaded");
    assert_eq!(written[0]["name"], "session_opened");
    assert_eq!(written[1]["name"], "engine_changed");
    assert_eq!(written[1]["value"]["baseline"], true);
    assert_eq!(written[1]["value"]["change"]["change"], "project_updated");
    assert_eq!(written[2]["value"]["change"]["change"], "session_updated");
    assert!(written[2]["value"].get("baseline").is_none());
    let recorded = written
        .iter()
        .position(|custom| {
            custom["name"] == "engine_changed"
                && custom["value"]["change"]["change"] == "todos_updated"
                && custom["value"]["change"]["row"]["session_id"] == session.id.as_str()
                && custom["value"]["change"]["row"]["todos"][0]["content"] == "write the record"
        })
        .expect("the todo change is recorded");
    let child = written.iter().position(|custom| {
        custom["value"]["change"]["change"] == "todos_updated"
            && custom["value"]["change"]["row"]["session_id"] != session.id.as_str()
    });
    assert!(child.is_some_and(|child| child < recorded), "{written:?}");
    let projected = written
        .iter()
        .position(|custom| custom["name"] == "todos_updated")
        .expect("the todo change is projected");
    assert!(recorded < projected, "{written:?}");
    cancel.cancel();
}
