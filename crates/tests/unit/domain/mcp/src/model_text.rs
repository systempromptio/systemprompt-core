use serde_json::json;
use systemprompt_extension::mcp::{MODEL_TEXT_BUDGET, body_text, fit_result, model_text};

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

fn wire_len(text: &str) -> usize {
    serde_json::to_string(text).expect("escaped").len() - 2
}

#[test]
fn a_fitted_result_keeps_text_and_structured_content_inside_one_budget() {
    let facts: Vec<_> = (0..40)
        .map(|n| {
            json!({
                "id": format!("fact-{n}"),
                "statement": format!("statement number {n} with \"quoted\" words and more words"),
                "note": null
            })
        })
        .collect();
    let output = json!({ "facts": facts, "next": "cursor" });
    let fitted = fit_result("40 facts", &output, None, 4096);
    let structured = fitted.structured.to_string();
    assert!(structured.len() <= 2048, "{}", structured.len());
    assert!(wire_len(&fitted.text) <= 2048 + 160, "{}", fitted.text);
    let kept = fitted.structured["facts"].as_array().expect("facts").len();
    assert!(kept > 0 && kept < 40);
    assert!(
        fitted.structured["facts"][0].get("note").is_some(),
        "structured content keeps its schema's null fields"
    );
    assert!(
        fitted
            .text
            .contains(&format!("{} more items not shown", 40 - kept)),
        "{}",
        fitted.text
    );
}

#[test]
fn a_long_string_in_structured_content_is_shortened_when_no_array_is_left() {
    let output = json!({ "topics": ["editing"], "guide": "x".repeat(5000) });
    let fitted = fit_result("guide: editing", &output, None, 2048);
    assert!(fitted.structured.to_string().len() <= 1024);
    assert_eq!(fitted.structured["topics"], json!(["editing"]));
    assert!(
        fitted.structured["guide"]
            .as_str()
            .expect("guide")
            .ends_with('…')
    );
}

#[test]
fn only_the_first_line_of_a_summary_leads_a_rendered_output() {
    let output = json!({ "guide": "## a\nbody" });
    let text = model_text("## a\nbody", &output, MODEL_TEXT_BUDGET);
    assert!(text.starts_with("## a\n{"), "{text}");
}

#[test]
fn a_text_body_over_budget_is_cut_at_a_line_and_says_what_was_left_out() {
    let body: String = (0..200).map(|n| format!("line {n}\n")).collect();
    let text = body_text("summary", &body, 512);
    assert!(wire_len(&text) <= 512, "{}", wire_len(&text));
    let (shown, note) = text.rsplit_once("\n[").expect("a note ends the text");
    assert!(shown.ends_with(|c: char| c.is_ascii_digit()), "{shown}");
    assert!(note.contains("more bytes of this text not shown"), "{note}");
    assert_eq!(body_text("summary", "short", 512), "summary\n\nshort");
}

#[test]
fn a_budget_of_zero_leaves_the_structured_content_whole() {
    let output = json!({ "deals": [{"id": "d1", "owner": null}] });
    let fitted = fit_result("1 deals", &output, None, 0);
    assert_eq!(fitted.structured, output);
    assert_eq!(fitted.text, "1 deals");
}
