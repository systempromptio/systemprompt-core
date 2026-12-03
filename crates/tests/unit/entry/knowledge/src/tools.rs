//! The knowledge tool definitions.

use systemprompt_identifiers::McpServerId;
use systemprompt_knowledge_entry::backend::DynKnowledgeBackend;
use systemprompt_knowledge_entry::mcp::{KnowledgeMcpTools, TOOL_NAMES};

use crate::backend::TestBackend;

fn tools() -> KnowledgeMcpTools {
    let backend: DynKnowledgeBackend = TestBackend::shared();
    KnowledgeMcpTools::new(backend, McpServerId::new("knowledge"))
}

#[test]
fn every_tool_is_listed_once_with_an_object_input_schema() {
    let listed = tools().list_tools();
    let names: Vec<&str> = listed.iter().map(|tool| tool.name.as_ref()).collect();
    assert_eq!(names, TOOL_NAMES);
    for tool in &listed {
        assert_eq!(
            tool.input_schema.get("type").and_then(|t| t.as_str()),
            Some("object"),
            "{}",
            tool.name
        );
        assert!(tool.output_schema.is_some(), "{}", tool.name);
    }
}

#[test]
fn only_the_reading_tools_are_read_only() {
    for tool in tools().list_tools() {
        let read_only = tool.annotations.as_ref().and_then(|a| a.read_only_hint) == Some(true);
        let writes = matches!(
            tool.name.as_ref(),
            "knowledge_create"
                | "knowledge_update"
                | "knowledge_move"
                | "knowledge_trash"
                | "knowledge_create_tree"
                | "knowledge_asset_upload"
        );
        assert_eq!(read_only, !writes, "{}", tool.name);
    }
}

#[test]
fn the_update_tool_takes_the_expected_revision() {
    let listed = tools().list_tools();
    let update = listed
        .iter()
        .find(|tool| tool.name == "knowledge_update")
        .unwrap();
    let properties = update.input_schema.get("properties").unwrap();
    assert!(properties.get("expected_revision").is_some());
    assert!(properties.get("variant").is_some());
}
