//! A start's model choice is trimmed, and refused when it is blank or
//! longer than the bound.

use systemprompt_agent_runs::remote::{ChoiceRefused, MAX_CHOICE_LEN, vet_model};
use systemprompt_identifiers::ModelId;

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
