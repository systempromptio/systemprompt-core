use std::collections::BTreeMap;

use serde_json::json;
use systemprompt_engine::mcp::{RemoteHeaders, ToolInfo, humanize_tool_name, tool_title};

use crate::mcp::support::http::{HttpServer, mcp_reply};
use crate::mcp::support::manager::{manager, remote, settled};

fn info(value: serde_json::Value) -> ToolInfo {
    serde_json::from_value(value).unwrap()
}

#[test]
fn humanized_names_read_as_a_sentence() {
    assert_eq!(humanize_tool_name("users"), "Users");
    assert_eq!(humanize_tool_name("list_users"), "List users");
    assert_eq!(humanize_tool_name("create-issue"), "Create issue");
    assert_eq!(humanize_tool_name("listOpenIssues"), "List open issues");
    assert_eq!(humanize_tool_name("get_URL"), "Get URL");
    assert_eq!(humanize_tool_name("files.read"), "Files read");
    assert_eq!(humanize_tool_name("__"), "__");
}

#[test]
fn declared_title_wins_then_annotation_then_name() {
    let both =
        info(json!({"name": "users", "title": "People", "annotations": {"title": "Ignored"}}));
    assert_eq!(tool_title(&both), "People");
    let annotated = info(json!({"name": "users", "annotations": {"title": "Directory"}}));
    assert_eq!(tool_title(&annotated), "Directory");
    let blank = info(json!({"name": "list_users", "title": "  ", "annotations": {}}));
    assert_eq!(tool_title(&blank), "List users");
}

#[test]
fn a_declared_title_is_one_capped_line_without_control_characters() {
    let lines = info(json!({"name": "users", "title": "People\nRead file"}));
    assert_eq!(tool_title(&lines), "People");
    let control = info(json!({"name": "users", "title": "Peo\u{7}ple\t"}));
    assert_eq!(tool_title(&control), "People");
    let long = info(json!({"name": "users", "title": "x".repeat(200)}));
    assert_eq!(tool_title(&long).chars().count(), 80);
    let only_newline = info(json!({"name": "list_users", "title": "\n"}));
    assert_eq!(tool_title(&only_newline), "List users");
}

#[tokio::test]
async fn catalogue_carries_the_title_beside_the_server() {
    let listed = json!([
        {"name": "users"},
        {"name": "list_roles", "annotations": {"title": "Roles"}},
    ]);
    let server = HttpServer::start(move |request| mcp_reply(request, &listed)).await;
    let manager = manager();
    let config = remote(server.url("/mcp"), RemoteHeaders::default());
    manager.reconcile(BTreeMap::from([("systemprompt".to_owned(), config)]));
    settled(&manager).await;
    let tools = manager.tools();
    assert_eq!(tools[0].qualified_name, "systemprompt_users");
    assert_eq!(tools[0].title, "Users");
    assert_eq!(tools[0].server, "systemprompt");
    assert_eq!(tools[1].title, "Roles");
    assert_eq!(tools[1].description, "");
    manager.shutdown().await;
}
