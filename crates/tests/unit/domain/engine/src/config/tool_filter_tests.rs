use serde_json::json;
use systemprompt_engine::config::ToolFilter;

fn filter(value: serde_json::Value) -> ToolFilter {
    ToolFilter::from_value(&value).unwrap()
}

#[test]
fn an_empty_child_takes_the_parent_whole() {
    let parent = filter(json!(["review"]));
    assert_eq!(ToolFilter::default().narrowed_by(&parent), parent);
    let open = ToolFilter::default().narrowed_by(&ToolFilter::default());
    assert!(open.is_empty());
    assert!(open.permits("anything"));
}

#[test]
fn a_child_allow_list_never_widens_its_parent() {
    let parent = filter(json!(["review", "deploy-*"]));
    let child = filter(json!(["deploy-*", "publish", "rev*"]));
    let narrowed = child.narrowed_by(&parent);
    assert!(narrowed.permits("review"));
    assert!(narrowed.permits("deploy-staging"));
    assert!(!narrowed.permits("publish"));
    assert!(!narrowed.permits("revert"));
    for name in ["review", "deploy-staging", "publish", "revert", "other"] {
        if narrowed.permits(name) {
            assert!(parent.permits(name) && child.permits(name), "{name}");
        }
    }
}

#[test]
fn a_parent_deny_is_added_and_nesting_keeps_every_level() {
    let parent = filter(json!({"github": false}));
    let child = filter(json!(["github", "systemprompt"]));
    let narrowed = child.narrowed_by(&parent);
    assert!(!narrowed.permits("github"));
    assert!(narrowed.permits("systemprompt"));
    assert!(narrowed.within.is_empty());

    let root = filter(json!(["a", "b"]));
    let middle = filter(json!(["b", "c"])).narrowed_by(&root);
    let leaf = filter(json!(["b", "c", "a"])).narrowed_by(&middle);
    assert!(leaf.permits("b"));
    assert!(!leaf.permits("a"));
    assert!(!leaf.permits("c"));
}

#[test]
fn a_narrowed_filter_round_trips_and_a_plain_one_keeps_its_shape() {
    let narrowed = filter(json!(["x"])).narrowed_by(&filter(json!(["x", "y"])));
    let value = serde_json::to_value(&narrowed).unwrap();
    assert_eq!(
        serde_json::from_value::<ToolFilter>(value).unwrap(),
        narrowed
    );
    let plain = serde_json::to_value(filter(json!(["x"]))).unwrap();
    assert_eq!(plain, json!({"allow": ["x"], "deny": []}));
}

#[test]
fn names_match_without_case_but_hyphen_and_underscore_differ() {
    let skills = filter(json!(["sales-pipeline"]));
    assert!(skills.permits("Sales-Pipeline"));
    assert!(skills.permits("sales-pipeline"));
    assert!(!skills.permits("sales_pipeline"));
    let servers = filter(json!(["crm_google"]));
    assert!(servers.permits("CRM_Google"));
    assert!(!servers.permits("crm-google"));
}
