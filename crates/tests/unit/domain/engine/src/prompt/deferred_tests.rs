use serde_json::json;
use systemprompt_engine::prompt::deferred::{
    GROUP_INDEX_MAX_CHARS, TOOL_SEARCH_DESCRIPTION, ToolGroup, group_index, groups_block,
    loaded_on_call, no_tools_matched, summary, tool_search_schema, tools_loaded,
};

fn group(name: &str, tools: &[&str]) -> ToolGroup {
    ToolGroup {
        name: name.to_owned(),
        tools: tools.iter().map(|tool| (*tool).to_owned()).collect(),
    }
}

#[test]
fn the_search_tool_description_stays_short() {
    assert!(TOOL_SEARCH_DESCRIPTION.len() < 400);
}

#[test]
fn a_group_line_strips_the_shared_prefix_and_samples_six_names() {
    let crm = group(
        "crm",
        &[
            "systemprompt_crm_list_leads",
            "systemprompt_crm_get_lead",
            "systemprompt_crm_update_lead",
            "systemprompt_crm_list_deals",
            "systemprompt_crm_get_deal",
            "systemprompt_crm_add_note",
            "systemprompt_crm_draft_email",
        ],
    );
    let index = group_index(&[crm]);
    assert_eq!(
        index,
        "- crm (7, systemprompt_crm_*): list_leads, get_lead, update_lead, list_deals, get_deal, add_note, …"
    );
}

#[test]
fn a_single_tool_keeps_its_whole_name() {
    let index = group_index(&[group("core", &["shell"])]);
    assert_eq!(index, "- core (1): shell");
}

#[test]
fn the_index_is_capped_and_says_how_many_groups_it_left_out() {
    let groups: Vec<ToolGroup> = (0..200)
        .map(|n| {
            group(
                &format!("group{n}"),
                &[format!("server_group{n}_tool").as_str()],
            )
        })
        .collect();
    let index = group_index(&groups);
    assert!(index.len() <= GROUP_INDEX_MAX_CHARS + 60, "{}", index.len());
    assert!(
        index.ends_with("more groups; search them with a query"),
        "{index}"
    );
}

#[test]
fn no_groups_add_no_block() {
    assert_eq!(groups_block(&[]), None);
    let block = groups_block(&[group("core", &["shell"])]).unwrap();
    assert!(block.starts_with("# Tool groups\n"));
    assert!(block.contains("tool_search"));
}

#[test]
fn the_schema_offers_the_groups_by_name() {
    let schema = tool_search_schema(&["core", "crm"]);
    assert_eq!(
        schema["properties"]["group"]["enum"],
        json!(["core", "crm"])
    );
    assert_eq!(schema["type"], "object");
}

#[test]
fn results_name_each_tool_with_one_line_and_no_schema() {
    let text = tools_loaded(&[("crm_list", "Lists leads.\nLong detail.")], &[]);
    assert!(text.contains("- crm_list: Lists leads."), "{text}");
    assert!(!text.contains("Long detail"), "{text}");
    assert!(no_tools_matched(&[group("crm", &["crm_list"])]).contains("- crm (1)"));
    assert_eq!(summary(&"x".repeat(400)).chars().count(), 161);
}

#[test]
fn a_call_to_a_deferred_tool_is_answered_with_its_schema() {
    let schema = json!({"type": "object", "properties": {"path": {"type": "string"}}});
    let text = loaded_on_call("glob", &schema);
    assert!(text.contains("glob"));
    assert!(text.contains("\"path\""), "{text}");
}
