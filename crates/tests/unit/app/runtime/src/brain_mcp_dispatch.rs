use rmcp::ErrorData as McpError;
use rmcp::model::CallToolResult;
use serde_json::{Value, json};
use systemprompt_brain::mcp::{BrainMcpTools, BrainToolCall, TOOL_NAMES};
use systemprompt_identifiers::McpServerId;
use systemprompt_mcp::McpToolExecutor;
use systemprompt_models::execution::context::RequestContext;
use systemprompt_models::mcp::{ClientProfile, STEP_META_KEY};

use crate::brain_consumer_start::{handle_for, tools};
use crate::documents_mcp_rig::rig;
use crate::documents_mcp_support::{ctx_for, registered};
use crate::mcp_dispatch::{executor, refused, request, succeeded};

async fn call(
    tools: &BrainMcpTools,
    executor: &McpToolExecutor,
    ctx: &RequestContext,
    name: &str,
    args: Value,
) -> Result<CallToolResult, McpError> {
    let request = request(name, args);
    tools
        .call(BrainToolCall {
            executor,
            request: &request,
            caller: &systemprompt_test_fixtures::fixture_verified_caller(
                executor.server_name(),
                ctx,
            ),
            client: &ClientProfile::unknown(),
        })
        .await
}

fn code(outcome: &Result<CallToolResult, McpError>) -> Option<String> {
    outcome
        .as_ref()
        .ok()
        .and_then(|result| result.structured_content.as_ref())
        .and_then(|content| content["code"].as_str())
        .map(str::to_owned)
}

#[tokio::test]
async fn every_brain_tool_dispatches_and_governing_tools_are_forbidden() {
    let r = rig(false).await;
    let tools = tools(&handle_for(&r));
    let exec = executor("brain").await;
    let user = registered("brain-dispatch").await;
    let ctx = ctx_for(Some(&user));
    let server = McpServerId::new("brain");

    let listed: Vec<String> = tools
        .list_tools(&server)
        .iter()
        .map(|tool| tool.name.to_string())
        .collect();
    assert_eq!(listed, TOOL_NAMES.to_vec());

    let guide = call(&tools, &exec, &ctx, "brain_guide", json!({})).await;
    assert!(succeeded(&guide), "{guide:?}");
    let search = call(
        &tools,
        &exec,
        &ctx,
        "brain_search",
        json!({ "query": "nothing" }),
    )
    .await;
    assert!(succeeded(&search), "{search:?}");

    for name in [
        "brain_search",
        "brain_propose",
        "brain_dispute",
        "brain_why",
        "brain_recall_preview",
    ] {
        let outcome = call(&tools, &exec, &ctx, name, json!({ "bogus": 1 })).await;
        assert!(refused(&outcome), "{name} accepted bad input: {outcome:?}");
    }

    for name in ["brain_confirm", "brain_erase", "brain_resolve"] {
        let outcome = call(&tools, &exec, &ctx, name, json!({})).await;
        assert!(refused(&outcome), "{name}: {outcome:?}");
        assert_eq!(code(&outcome).as_deref(), Some("agent_forbidden"), "{name}");
    }

    let unknown = call(&tools, &exec, &ctx, "brain_nope", json!({}))
        .await
        .expect_err("unknown tool");
    assert!(unknown.message.contains("Unknown tool: 'brain_nope'"));
    assert!(unknown.message.contains("brain_search"));
}

#[tokio::test]
async fn recall_tools_list_with_their_step_metadata_on_the_wire() {
    let r = rig(false).await;
    let tools = tools(&handle_for(&r));
    let server = McpServerId::new("brain");

    for tool in tools.list_tools(&server) {
        let wire = serde_json::to_value(&tool).expect("tool serialises");
        let recall = wire
            .get("_meta")
            .and_then(|meta| meta.get(STEP_META_KEY))
            .and_then(|step| step.get("recall"));
        let declares = matches!(tool.name.as_ref(), "brain_search" | "brain_recall_preview");
        if declares {
            assert_eq!(recall, Some(&Value::Bool(true)), "{}", tool.name);
        } else {
            assert_eq!(recall, None, "{}", tool.name);
        }
    }
}
