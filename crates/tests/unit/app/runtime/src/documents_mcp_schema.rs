use systemprompt_documents::mcp::{DocumentsMcpTools, TOOL_NAMES};
use systemprompt_identifiers::McpServerId;

use crate::documents_mcp_support::{SERVER, harness};

const READ_ONLY: [&str; 8] = [
    "documents_list",
    "documents_search",
    "documents_read",
    "documents_history",
    "documents_access",
    "documents_export",
    "documents_guide",
    "documents_people",
];

#[tokio::test]
async fn tool_list_matches_the_plan_in_order() {
    let h = harness().await;
    let names: Vec<String> = h
        .tools
        .list_tools()
        .iter()
        .map(|tool| tool.name.to_string())
        .collect();
    assert_eq!(names, TOOL_NAMES.map(str::to_owned).to_vec());
    assert_eq!(DocumentsMcpTools::tool_names(), &TOOL_NAMES);
}

#[tokio::test]
async fn the_tool_list_stays_under_its_documented_budget() {
    let h = harness().await;
    let bytes = serde_json::to_vec(&h.tools.list_tools())
        .expect("tool list")
        .len();
    assert!(bytes < 10240, "{bytes} bytes");
}

#[tokio::test]
async fn every_tool_declares_its_artifact_type_and_nothing_more() {
    let h = harness().await;
    for tool in h.tools.list_tools() {
        let output = tool.output_schema.as_ref().expect("declared output type");
        assert_eq!(output.len(), 2, "{} output schema is terse", tool.name);
        assert_eq!(output.get("type").and_then(|t| t.as_str()), Some("object"));
        assert!(
            output
                .get("x-artifact-type")
                .and_then(|t| t.as_str())
                .is_some_and(|t| !t.is_empty()),
            "{} declares its artifact type",
            tool.name
        );
    }
}

#[tokio::test]
async fn every_input_schema_is_an_object() {
    let h = harness().await;
    for tool in h.tools.list_tools() {
        assert_eq!(
            tool.input_schema.get("type").and_then(|t| t.as_str()),
            Some("object"),
            "{} inputSchema.type",
            tool.name
        );
    }
}

#[tokio::test]
async fn read_only_annotations_follow_the_plan() {
    let h = harness().await;
    for tool in h.tools.list_tools() {
        let read_only = tool
            .annotations
            .as_ref()
            .and_then(|a| a.read_only_hint)
            .unwrap_or(false);
        assert_eq!(
            read_only,
            READ_ONLY.contains(&tool.name.as_ref()),
            "{} read_only",
            tool.name
        );
    }
}

#[tokio::test]
async fn documents_tools_refuse_a_disabled_store_and_name_the_switch() {
    use systemprompt_documents::mcp::{DocumentsMcpError, documents_tools};
    use systemprompt_mcp_host::HostContext;
    use systemprompt_test_fixtures::{host_child_env, init_services_bootstrap};

    let bootstrap = init_services_bootstrap("mcp_servers: {}\n");
    std::fs::write(
        bootstrap.services_path.join("config/files.yaml"),
        "files:\n  documents:\n    enabled: false\n",
    )
    .expect("disable the document store");
    let env = host_child_env(&bootstrap);
    systemprompt_test_fixtures::seed_fixture_system_admin(
        &systemprompt_test_fixtures::test_db_pool().await,
    )
    .await
    .expect("seed the system admin");
    let disabled = HostContext::boot(
        systemprompt_extension::artifact_ui::HostRole::McpServer,
        |name| env.get(name).cloned(),
        crate::boot::core_admit(),
    )
    .await
    .expect("host context");
    let err = documents_tools(&disabled, McpServerId::new(SERVER))
        .expect_err("a disabled store builds no tools");
    assert!(matches!(err, DocumentsMcpError::Disabled { .. }), "{err:?}");
    assert!(err.to_string().contains("files.documents.enabled"), "{err}");

    std::fs::write(
        bootstrap.services_path.join("config/files.yaml"),
        "files:\n  documents:\n    enabled: true\n",
    )
    .expect("write files.yaml");
    let enabled = HostContext::boot(
        systemprompt_extension::artifact_ui::HostRole::McpServer,
        |name| env.get(name).cloned(),
        crate::boot::core_admit(),
    )
    .await
    .expect("host context");
    let tools = documents_tools(&enabled, McpServerId::new(SERVER))
        .expect("an enabled store builds the tools");
    assert_eq!(tools.server_name().as_str(), SERVER);
}
