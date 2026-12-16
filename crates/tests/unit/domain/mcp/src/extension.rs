//! Unit tests for `McpExtension`.

use systemprompt_extension::prelude::*;
use systemprompt_mcp::McpExtension;

#[test]
fn test_metadata_id_and_name() {
    let ext = McpExtension;
    let meta = ext.metadata();
    assert_eq!(meta.id, "mcp");
    assert_eq!(meta.name, "MCP");
    assert!(!meta.version.is_empty());
}

#[test]
fn test_dependencies_contains_users() {
    let ext = McpExtension;
    let deps = ext.dependencies();
    assert!(deps.iter().any(|d| *d == "users"));
}

#[test]
fn test_schemas_nine_tables() {
    let ext = McpExtension;
    let schemas = ext.schemas();
    assert_eq!(
        schemas
            .iter()
            .filter(|schema| schema.table.is_some())
            .count(),
        9
    );
}

#[test]
fn test_schemas_table_names_match_expected() {
    let ext = McpExtension;
    let schemas = ext.schemas();
    let names: Vec<&str> = schemas.iter().filter_map(|s| s.table.as_deref()).collect();
    assert!(names.contains(&"mcp_tool_executions"));
    assert!(names.contains(&"mcp_sessions"));
    assert!(names.contains(&"mcp_artifacts"));
    assert!(!names.contains(&"mcp_proxy_identities"));
    assert!(names.contains(&"mcp_external_sessions"));
    assert!(names.contains(&"mcp_event_retention"));
    assert!(names.contains(&"tool_result_ingest_marks"));
}

#[test]
fn no_reporting_capture_or_privacy_sql_is_registered() {
    assert!(
        McpExtension
            .schemas()
            .iter()
            .all(|schema| !schema.sql.contains("reporting")),
        "the reporting projection is retired"
    );
}
