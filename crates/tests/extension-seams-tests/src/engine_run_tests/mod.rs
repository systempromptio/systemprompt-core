use std::ffi::OsString;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::json;
use systemprompt::engine::config::{Layout, Paths};
use systemprompt::engine::llm::HttpTransport;
use systemprompt::engine::mcp::ClientInfo;
use systemprompt::engine::run::{
    Engine, EngineEvent, EngineExtension, EngineOptions, ExtensionSet, PromptInput, RunStatus,
};
use systemprompt::engine::store::Store;
use systemprompt_models::session::run::Delivery;
use systemprompt_scripted_instance::{
    Expect, ModelFixture, ModelScript, RecordedBody, Respond, Route, ScriptedInstance, StopReason,
    ToolCall as ScriptedCall, Turn, Usage as TurnUsage,
};
use tokio::sync::broadcast;
use url::Url;

use rig::{FixtureEngine, FixtureGovernor, MODEL, TOOL};

mod rig;

fn turn(respond: Respond, stop: StopReason) -> Turn {
    Turn {
        expect: Expect::default(),
        respond: vec![respond],
        stop: Some(stop),
        usage: Some(TurnUsage {
            input: 10,
            output: 5,
        }),
        fault: None,
    }
}

fn script() -> ModelScript {
    ModelScript::from_turns(vec![
        turn(
            Respond::ToolCall(ScriptedCall {
                id: "call_1".to_owned(),
                name: TOOL.to_owned(),
                input: json!({"text": "hi"}),
                argument_chunks: Vec::new(),
            }),
            StopReason::ToolUse,
        ),
        turn(Respond::Text("Echo heard.".to_owned()), StopReason::End),
    ])
}

fn paths(root: &std::path::Path) -> Paths {
    Paths {
        home: root.join("home"),
        data: root.join("data"),
        config: root.join("config"),
        cache: root.join("cache"),
        state: root.join("state"),
        tmp: root.join("tmp"),
    }
}

async fn idle(events: &mut broadcast::Receiver<EngineEvent>) {
    let wait = async {
        loop {
            match events.recv().await {
                Ok(EngineEvent::Status {
                    status: RunStatus::Idle,
                    ..
                }) => return,
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {},
                Err(broadcast::error::RecvError::Closed) => panic!("the event feed closed"),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(60), wait)
        .await
        .expect("the run settled");
}

fn model_bodies(instance: &ScriptedInstance) -> Vec<String> {
    instance
        .requests()
        .into_iter()
        .filter(|record| record.route == Route::Messages)
        .filter_map(|record| match record.body {
            RecordedBody::Json(value) => Some(value.to_string()),
            RecordedBody::Empty | RecordedBody::Bytes(_) => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_extension_tool_runs_through_the_engine_on_the_extension_codec() {
    let instance = ScriptedInstance::builder()
        .models([ModelFixture::messages(MODEL)])
        .script(script())
        .start()
        .await
        .expect("instance");
    let dir = tempfile::tempdir().expect("root");
    let root = dir.path().canonicalize().expect("canonical root");
    let project = root.join("project");
    std::fs::create_dir_all(project.join(".git")).expect("project");
    let bodies = Arc::new(AtomicUsize::new(0));
    let store = Store::open_in_memory().expect("store");
    let fixture: Arc<dyn EngineExtension> = Arc::new(FixtureEngine {
        bodies: Arc::clone(&bodies),
    });
    let base = Url::parse(&format!("{}/v1", instance.base_url().trim_end_matches('/')))
        .expect("model base");
    let engine = Engine::new(EngineOptions {
        paths: paths(&root),
        layout: Layout::new(".fixture", "fixture.json"),
        store,
        governor: Arc::new(FixtureGovernor {
            base,
            token: instance.pat().as_str().to_owned(),
        }),
        transport: Arc::new(HttpTransport::new().expect("transport")),
        client_info: ClientInfo::new("extension-seams-tests", "0"),
        search_path: Some(OsString::new()),
        path_ext: None,
        extensions: ExtensionSet::resolve([fixture]).expect("extensions"),
        lsp_client_name: None,
    })
    .expect("engine");

    let session = engine.create(&project).await.expect("session").id;
    engine
        .store()
        .set_title(&session, "fixture session")
        .expect("titled");
    let mut events = engine.subscribe();
    engine
        .prompt(PromptInput {
            session_id: session.clone(),
            directory: project.clone(),
            text: "Echo hi".to_owned(),
            attachments: Vec::new(),
            agent: None,
            resume_agent: None,
            model: None,
            delivery: Delivery::Steer,
            form: None,
            effort: None,
            approval: None,
            activate: Vec::new(),
        })
        .await
        .expect("prompted");
    idle(&mut events).await;

    let sent = model_bodies(&instance);
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(sent[0].contains(TOOL), "{}", sent[0]);
    assert!(sent[0].contains("# Fixture notes"), "{}", sent[0]);
    assert!(sent[1].contains("fixture echoed hi"), "{}", sent[1]);
    assert!(bodies.load(Ordering::SeqCst) >= 2);
    engine.shutdown().await;
    instance.shutdown().await.expect("shutdown");
}
