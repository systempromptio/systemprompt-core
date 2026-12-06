//! A start's model and effort choices are trimmed; a blank model and either
//! longer than the bound are refused, and a blank effort level is none.

use systemprompt_agent_runs::remote::{ChoiceRefused, MAX_CHOICE_LEN, vet_effort, vet_model};
use systemprompt_identifiers::ModelId;
use systemprompt_models::ai::EffortLevel;

#[test]
fn an_absent_model_stays_absent() {
    assert_eq!(vet_model(None), Ok(None));
}

#[test]
fn a_model_is_trimmed() {
    assert_eq!(
        vet_model(Some(ModelId::new("  claude-test \n"))),
        Ok(Some(ModelId::new("claude-test")))
    );
}

#[test]
fn a_blank_model_is_refused() {
    for blank in ["", "   ", "\t\n"] {
        assert_eq!(
            vet_model(Some(ModelId::new(blank))),
            Err(ChoiceRefused::BlankModel),
            "{blank:?} was not refused"
        );
    }
}

#[test]
fn a_model_past_the_bound_is_refused() {
    let longest = "m".repeat(MAX_CHOICE_LEN);
    assert_eq!(
        vet_model(Some(ModelId::new(longest.clone()))),
        Ok(Some(ModelId::new(longest)))
    );
    assert_eq!(
        vet_model(Some(ModelId::new("m".repeat(MAX_CHOICE_LEN + 1)))),
        Err(ChoiceRefused::TooLong { field: "model" })
    );
}

#[test]
fn an_effort_level_is_trimmed_and_a_blank_one_is_none() {
    assert_eq!(vet_effort(None), Ok(None));
    assert_eq!(
        vet_effort(Some(EffortLevel::new("high"))),
        Ok(Some(EffortLevel::new("high")))
    );
    let untrimmed: EffortLevel = serde_json::from_str("\" max \"").unwrap();
    assert_eq!(
        vet_effort(Some(untrimmed)),
        Ok(Some(EffortLevel::new("max")))
    );
    let blank: EffortLevel = serde_json::from_str("\"   \"").unwrap();
    assert_eq!(vet_effort(Some(blank)), Ok(None));
}

#[test]
fn an_effort_level_past_the_bound_is_refused() {
    assert_eq!(
        vet_effort(Some(EffortLevel::new("e".repeat(MAX_CHOICE_LEN + 1)))),
        Err(ChoiceRefused::TooLong { field: "effort" })
    );
}
