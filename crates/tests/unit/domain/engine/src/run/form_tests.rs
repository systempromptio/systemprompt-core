//! A submitted form in a real run: stored on the user message as its own
//! part and handed to the model as one line per value.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use systemprompt_models::session::run::Delivery;
use systemprompt_models::session::{ArtifactId, Cell, FormSubmission, FormValue, PartBody};

use crate::run::support::{
    Scripted, TestGovernor, harness, prompt, text_reply, titled_session, wait_idle,
};

fn submission() -> FormSubmission {
    FormSubmission {
        artifact_id: ArtifactId::new("art-1"),
        version: 2,
        values: vec![
            FormValue {
                key: "email".into(),
                value: Cell::Text("a@b.c".into()),
            },
            FormValue {
                key: "seats".into(),
                value: Cell::Number(3.0),
            },
            FormValue {
                key: "urgent".into(),
                value: Cell::Bool(true),
            },
        ],
    }
}

#[tokio::test]
async fn a_submitted_form_is_stored_and_reaches_the_model() {
    let transport = Arc::new(Scripted::with(vec![(200, text_reply("Thanks."))]));
    let harness = harness(Arc::new(TestGovernor::default()), Arc::clone(&transport));
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();

    let mut input = prompt(&harness, &id, "Here you go", Delivery::Steer);
    input.form = Some(submission());
    harness.engine.prompt(input).await.unwrap();
    wait_idle(&mut events, &id).await;

    let messages = harness.engine.messages(&id).await.unwrap();
    let form = submission();
    assert!(messages[0].parts.iter().any(|part| part.body
        == PartBody::FormSubmission {
            artifact_id: form.artifact_id.clone(),
            version: form.version,
            values: form.values.clone(),
        }));
    let request = transport.requests()[0].to_string();
    for line in [
        "Form art-1 (version 2) submitted:",
        "email: a@b.c",
        "seats: 3",
        "urgent: true",
        "Here you go",
    ] {
        assert!(request.contains(line), "{line} missing from {request}");
    }
    harness.engine.shutdown().await;
}

#[tokio::test]
async fn a_form_alone_is_a_prompt() {
    let transport = Arc::new(Scripted::with(vec![(200, text_reply("Thanks."))]));
    let harness = harness(Arc::new(TestGovernor::default()), Arc::clone(&transport));
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();

    let mut input = prompt(&harness, &id, "", Delivery::Steer);
    input.form = Some(submission());
    harness.engine.prompt(input).await.unwrap();
    wait_idle(&mut events, &id).await;

    let request = transport.requests()[0].to_string();
    let block = "Form art-1 (version 2) submitted:\\nemail: a@b.c\\nseats: 3\\nurgent: true";
    assert!(request.contains(block), "{request}");
    harness.engine.shutdown().await;
}
