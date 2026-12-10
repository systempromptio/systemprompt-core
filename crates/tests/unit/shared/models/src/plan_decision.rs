//! How a plan is asked about, answered and read back.

use serde_json::json;
use systemprompt_models::session::run::{PlanDecision, PlanProposal, Question};

fn said(answers: &[&str]) -> Vec<Vec<String>> {
    vec![answers.iter().map(|answer| (*answer).to_owned()).collect()]
}

fn plan() -> PlanProposal {
    PlanProposal {
        title: "Tidy".to_owned(),
        markdown: "1. Sort".to_owned(),
    }
}

#[test]
fn every_decision_is_read_from_the_answers_it_writes() {
    for decision in [
        PlanDecision::Accepted,
        PlanDecision::Changes("by date".to_owned()),
        PlanDecision::Kept,
    ] {
        assert_eq!(PlanDecision::from_answers(&decision.answers()), decision);
    }
}

#[test]
fn only_a_plain_accept_accepts() {
    assert_eq!(
        PlanDecision::from_answers(&said(&["Accept plan", "but by date"])),
        PlanDecision::Changes("but by date".to_owned())
    );
    for answers in [
        said(&["Accept plan", "Keep planning"]),
        said(&[" "]),
        Vec::new(),
    ] {
        assert_eq!(PlanDecision::from_answers(&answers), PlanDecision::Kept);
    }
}

#[test]
fn the_model_is_told_the_decision_and_a_stored_call_says_it_back() {
    for decision in [
        PlanDecision::Accepted,
        PlanDecision::Changes("by date\n\nand name".to_owned()),
    ] {
        let output = decision.output().expect("a decision is told");
        assert_eq!(PlanDecision::from_output(&output), Some(decision));
    }
    assert_eq!(PlanDecision::Kept.output(), None);
    assert_eq!(PlanDecision::from_output("Something else"), None);
}

#[test]
fn a_question_without_a_plan_reads_and_writes_as_before() {
    let old = json!({"question": "Which?", "header": "", "options": [], "multiple": false});
    let read: Question = serde_json::from_value(old.clone()).expect("an old question reads");
    assert_eq!(read.plan, None);
    assert_eq!(serde_json::to_value(&read).expect("it writes"), old);
}

#[test]
fn a_plan_question_carries_the_plan_and_two_answers() {
    let question = plan().question();
    let labels: Vec<&str> = question
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(labels, ["Accept plan", "Keep planning"]);
    assert!(question.free_text);
    let written = serde_json::to_value(&question).expect("it writes");
    assert_eq!(written["plan"], json!({"title": "Tidy", "plan": "1. Sort"}));
}
