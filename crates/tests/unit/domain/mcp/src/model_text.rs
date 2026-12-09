use serde_json::json;
use systemprompt_extension::mcp::{MODEL_TEXT_BUDGET, model_text};

#[test]
fn a_small_output_follows_the_summary_compactly_without_empty_fields() {
    let output = json!({
        "deals": [{"id": "d1", "name": "Acme", "owner": null, "notes": "", "tags": []}],
        "next_cursor": null
    });
    let text = model_text("1 deals", &output, MODEL_TEXT_BUDGET);
    assert_eq!(
        text,
        "1 deals\n{\"deals\":[{\"id\":\"d1\",\"name\":\"Acme\"}]}"
    );
}

#[test]
fn a_large_array_is_cut_at_whole_items_and_says_what_was_left_out() {
    let deals: Vec<_> = (0..200)
        .map(|n| json!({"id": format!("deal-{n}"), "name": format!("Deal number {n}")}))
        .collect();
    let output = json!({ "deals": deals });
    let text = model_text("200 deals", &output, 1024);
    let (rendered, note) = text
        .split_once("\n[")
        .expect("a note follows the rendering");
    let json_part = rendered.strip_prefix("200 deals\n").expect("summary first");
    assert!(json_part.len() <= 1024, "{}", json_part.len());
    let parsed: serde_json::Value = serde_json::from_str(json_part).expect("whole JSON");
    let kept = parsed["deals"].as_array().expect("deals").len();
    assert!(kept > 0 && kept < 200);
    assert!(
        note.starts_with(&format!("{} more items not shown", 200 - kept)),
        "{note}"
    );
    assert!(note.contains("fetch one record by id"), "{note}");
}

#[test]
fn a_budget_of_zero_appends_nothing() {
    let output = json!({"deals": [{"id": "d1"}]});
    assert_eq!(model_text("1 deals", &output, 0), "1 deals");
}

#[test]
fn an_output_with_nothing_left_after_pruning_is_the_summary() {
    assert_eq!(model_text("0 deals", &json!({"deals": []}), 64), "0 deals");
}
