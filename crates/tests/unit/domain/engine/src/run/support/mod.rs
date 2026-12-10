use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use systemprompt_engine::config::{Layout, Paths};
use systemprompt_engine::llm::{ChatCodec, Transport};
use systemprompt_engine::mcp::ClientInfo;
use systemprompt_engine::run::{
    Engine, EngineEvent, EngineExtension, EngineOptions, ExtensionSet, Governor, PermissionAsk,
    PromptInput, RunStatus, StoreArtifacts, StoreTodos, artifact, plan, question, todo,
};
use systemprompt_engine::store::{SessionId, Store};
use systemprompt_models::session::run::{Delivery, ModelProtocolId, ModelSpec, Supports};
use systemprompt_models::session::{MessageWithParts, PartBody, ToolState};
use tokio::sync::broadcast;

mod extensions;
mod fakes;
mod null_governor;

pub(crate) use extensions::{Probe, Recorder, Reviewing, Switch, read_then};
pub(crate) use fakes::{Scripted, TestGovernor, text_reply, tool_reply};
pub(crate) use null_governor::NullGovernor;

const SETTLE: Duration = Duration::from_secs(30);

pub(crate) fn model() -> ModelSpec {
    ModelSpec {
        cost: None,
        provider: None,
        id: "test-model".to_owned(),
        name: "Test model".to_owned(),
        protocol: ModelProtocolId::new(ChatCodec::ID),
        context_window: 200_000,
        max_output: 4_096,
        supports: Supports {
            tool_calls: true,
            ..Supports::default()
        },
        effort: Vec::new(),
    }
}

pub(crate) struct Harness {
    _dir: tempfile::TempDir,
    pub(crate) engine: Engine,
    pub(crate) project: PathBuf,
}

pub(crate) fn harness(governor: Arc<dyn Governor>, transport: Arc<Scripted>) -> Harness {
    harness_with(governor, transport, None)
}

pub(crate) fn harness_on<T: Transport + 'static>(
    governor: Arc<dyn Governor>,
    transport: Arc<T>,
) -> Harness {
    harness_extended(governor, transport, None, Vec::new())
}

pub(crate) fn harness_with(
    governor: Arc<dyn Governor>,
    transport: Arc<Scripted>,
    settings: Option<&str>,
) -> Harness {
    harness_extended(governor, transport, settings, Vec::new())
}

pub(crate) fn harness_extended<T: Transport + 'static>(
    governor: Arc<dyn Governor>,
    transport: Arc<T>,
    settings: Option<&str>,
    extensions: Vec<Arc<dyn EngineExtension>>,
) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let paths = Paths {
        home: root.join("home"),
        data: root.join("data"),
        config: root.join("config"),
        cache: root.join("cache"),
        state: root.join("state"),
        tmp: root.join("tmp"),
    };
    let project = root.join("project");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    std::fs::write(project.join("notes.txt"), "hello from the notes file\n").unwrap();
    if let Some(settings) = settings {
        std::fs::write(project.join("harness.json"), settings).unwrap();
    }
    let store = Store::open_in_memory().unwrap();
    let extensions = ExtensionSet::resolve(builtins(&store).into_iter().chain(extensions)).unwrap();
    let engine = Engine::new(EngineOptions {
        paths,
        layout: Layout::new(".harness", "harness.json"),
        store,
        governor,
        transport,
        client_info: ClientInfo::new("harness-test", "0"),
        search_path: Some(OsString::new()),
        path_ext: None,
        extensions,
        lsp_client_name: None,
    })
    .unwrap();
    Harness {
        _dir: dir,
        engine,
        project,
    }
}

pub(crate) fn builtins(store: &Store) -> Vec<Arc<dyn EngineExtension>> {
    vec![
        todo::extension(Arc::new(StoreTodos::new(store.clone()))),
        artifact::extension(Arc::new(StoreArtifacts::new(store.clone()))),
        question::extension(),
        plan::extension(),
    ]
}

pub(crate) async fn titled_session(harness: &Harness) -> SessionId {
    let session = harness.engine.create(&harness.project).await.unwrap();
    harness
        .engine
        .store()
        .set_title(&session.id, "test session")
        .unwrap();
    session.id
}

pub(crate) fn prompt(
    harness: &Harness,
    session: &SessionId,
    text: &str,
    delivery: Delivery,
) -> PromptInput {
    PromptInput {
        session_id: session.clone(),
        directory: harness.project.clone(),
        text: text.to_owned(),
        attachments: Vec::new(),
        agent: None,
        resume_agent: None,
        model: None,
        delivery,
        form: None,
        effort: None,
        approval: None,
        activate: Vec::new(),
    }
}

pub(crate) async fn wait_idle(events: &mut broadcast::Receiver<EngineEvent>, session: &SessionId) {
    let settled = async {
        loop {
            match events.recv().await {
                Ok(EngineEvent::Status {
                    session: id,
                    status: RunStatus::Idle,
                }) if &id == session => return,
                Ok(EngineEvent::PermissionAsked(ask)) => {
                    panic!("unexpected permission request for {}", ask.permission)
                },
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {},
                Err(broadcast::error::RecvError::Closed) => panic!("the event feed closed"),
            }
        }
    };
    tokio::time::timeout(SETTLE, settled)
        .await
        .expect("the run did not settle");
}

pub(crate) async fn wait_idle_answering<F>(
    events: &mut broadcast::Receiver<EngineEvent>,
    session: &SessionId,
    mut answer: F,
) -> usize
where
    F: FnMut(&PermissionAsk),
{
    let settled = async {
        let mut asked = 0;
        loop {
            match events.recv().await {
                Ok(EngineEvent::PermissionAsked(ask)) => {
                    asked += 1;
                    answer(&ask);
                },
                Ok(EngineEvent::Status {
                    session: id,
                    status: RunStatus::Idle,
                }) if &id == session => return asked,
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {},
                Err(broadcast::error::RecvError::Closed) => panic!("the event feed closed"),
            }
        }
    };
    tokio::time::timeout(SETTLE, settled)
        .await
        .expect("the run did not settle")
}

pub(crate) fn texts(message: &MessageWithParts) -> String {
    message
        .parts
        .iter()
        .filter_map(|part| match &part.body {
            PartBody::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

pub(crate) fn tool_state(messages: &[MessageWithParts]) -> ToolState {
    messages
        .iter()
        .flat_map(|message| message.parts.iter())
        .find_map(|part| match &part.body {
            PartBody::Tool { state, .. } => Some((**state).clone()),
            _ => None,
        })
        .expect("a tool part")
}

pub(crate) fn tool_names(request: &Value) -> Vec<String> {
    request["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}
