use serde_json::json;
use systemprompt_models::bridge::manifest::AgentEntry;
use systemprompt_models::plugin::ToolPatterns;

fn older_entry() -> serde_json::Value {
    json!({
        "id": "a1",
        "name": "agent1",
        "display_name": "Agent 1",
        "description": "d",
        "version": "1.0",
        "endpoint": "/api/agent1",
        "enabled": true,
        "is_default": false,
        "is_primary": true
    })
}

#[test]
fn an_entry_without_tool_filters_reads_and_writes_as_before() {
    let entry: AgentEntry = serde_json::from_value(older_entry()).unwrap();
    assert!(entry.tools.is_empty());
    assert!(entry.eager.is_empty());
    let written = serde_json::to_value(&entry).unwrap();
    assert!(written.get("tools").is_none(), "{written}");
    assert!(written.get("eager").is_none(), "{written}");
}

#[test]
fn an_entry_with_tool_filters_round_trips() {
    let mut value = older_entry();
    value["tools"] = json!({"include": ["read", "crm_*"], "exclude": ["crm_delete"]});
    value["eager"] = json!({"include": ["read"]});
    let entry: AgentEntry = serde_json::from_value(value).unwrap();
    assert_eq!(
        entry.eager,
        ToolPatterns {
            include: vec!["read".to_owned()],
            exclude: Vec::new(),
        }
    );
    let written = serde_json::to_value(&entry).unwrap();
    assert_eq!(written["tools"]["exclude"], json!(["crm_delete"]));
    assert_eq!(written["eager"], json!({"include": ["read"]}));
    let again: AgentEntry = serde_json::from_value(written).unwrap();
    assert_eq!(again.tools, entry.tools);
}
