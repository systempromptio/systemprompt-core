use std::sync::Arc;

use serde_json::{Value, json};
use systemprompt_engine::prompt::tool_names;
use systemprompt_engine::run::PromptInput;
use systemprompt_engine::store::SessionId;
use systemprompt_engine::tools::names;
use systemprompt_models::session::ToolState;
use systemprompt_models::session::run::Delivery;

use crate::run::support::{
    Harness, Scripted, TestGovernor, harness_with, prompt, text_reply, titled_session,
    tool_names as offered, tool_reply, tool_state, wait_idle,
};

const EAGER: &str = r#"{"agent": {"build": {"eager": ["read", "grep"]}}}"#;

async fn run(
    settings: &str,
    replies: Vec<String>,
    activate: Vec<String>,
) -> (Harness, SessionId, Vec<Value>) {
    let transport = Arc::new(Scripted::with(
        replies.into_iter().map(|reply| (200, reply)).collect(),
    ));
    let harness = harness_with(
        Arc::new(TestGovernor::default()),
        Arc::clone(&transport),
        Some(settings),
    );
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();
    let input = PromptInput {
        activate,
        ..prompt(&harness, &id, "Hello", Delivery::Steer)
    };
    harness.engine.prompt(input).await.unwrap();
    wait_idle(&mut events, &id).await;
    (harness, id, transport.requests())
}

fn system_text(request: &Value) -> String {
    request["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|message| message["role"] == "system")
        .map(Value::to_string)
        .collect()
}

#[tokio::test]
async fn without_an_eager_filter_every_permitted_tool_is_sent() {
    let (harness, _, requests) = run("{}", vec![text_reply("Fine.")], Vec::new()).await;
    let tools = offered(&requests[0]);
    for name in [
        names::READ,
        names::GREP,
        names::WRITE,
        names::GLOB,
        names::TODO,
    ] {
        assert!(tools.iter().any(|tool| tool == name), "{name}: {tools:?}");
    }
    assert!(
        !tools.iter().any(|tool| tool == tool_names::TOOL_SEARCH),
        "{tools:?}"
    );
    assert!(!system_text(&requests[0]).contains("# Tool groups"));
    harness.engine.shutdown().await;
}

#[tokio::test]
async fn an_eager_filter_sends_its_tools_and_defers_the_rest() {
    let (harness, _, requests) = run(EAGER, vec![text_reply("Fine.")], Vec::new()).await;
    assert_eq!(
        offered(&requests[0]),
        vec![names::READ, names::GREP, tool_names::TOOL_SEARCH]
    );
    let system = system_text(&requests[0]);
    assert!(system.contains("# Tool groups"), "{system}");
    assert!(system.contains("core ("), "{system}");
    harness.engine.shutdown().await;
}

#[tokio::test]
async fn tool_search_loads_tools_in_the_order_they_were_found() {
    let replies = vec![
        tool_reply(
            "call_1",
            tool_names::TOOL_SEARCH,
            &json!({"names": ["write"]}),
        ),
        tool_reply(
            "call_2",
            tool_names::TOOL_SEARCH,
            &json!({"query": "glob", "limit": 1}),
        ),
        text_reply("Done."),
    ];
    let (harness, _, requests) = run(EAGER, replies, Vec::new()).await;
    let eager = [names::READ, names::GREP, tool_names::TOOL_SEARCH];
    assert_eq!(offered(&requests[0]), eager);
    assert_eq!(
        offered(&requests[1]),
        [&eager[..], &[names::WRITE][..]].concat()
    );
    assert_eq!(
        offered(&requests[2]),
        [&eager[..], &[names::WRITE, names::GLOB][..]].concat()
    );
    assert_eq!(system_text(&requests[0]), system_text(&requests[2]));
    harness.engine.shutdown().await;
}

#[tokio::test]
async fn a_call_to_a_deferred_tool_loads_it_and_returns_its_schema() {
    let replies = vec![
        tool_reply("call_1", names::GLOB, &json!({"pattern": "*.txt"})),
        text_reply("Done."),
    ];
    let (harness, id, requests) = run(EAGER, replies, Vec::new()).await;
    let messages = harness.engine.messages(&id).await.unwrap();
    match tool_state(&messages) {
        ToolState::Completed { output, .. } => {
            assert!(output.contains("is now loaded"), "{output}");
            assert!(output.contains("pattern"), "{output}");
        },
        other => panic!("the deferred call was not answered: {other:?}"),
    }
    assert!(offered(&requests[1]).iter().any(|tool| tool == names::GLOB));
    harness.engine.shutdown().await;
}

#[tokio::test]
async fn a_prompt_activates_deferred_tools_before_the_first_step() {
    let activate = vec!["glob".to_owned(), "fet*".to_owned()];
    let (harness, _, requests) = run(EAGER, vec![text_reply("Fine.")], activate).await;
    assert_eq!(
        offered(&requests[0]),
        vec![
            names::READ,
            names::GREP,
            tool_names::TOOL_SEARCH,
            names::GLOB,
            names::FETCH
        ]
    );
    harness.engine.shutdown().await;
}
