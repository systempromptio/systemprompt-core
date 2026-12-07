//! A prompt that names no model, on a session and an agent that name none,
//! runs on the user's settings model, else the instance's default when it is
//! on offer, else the first model on offer.

use std::sync::Arc;

use systemprompt_models::session::run::{Delivery, ModelSpec};

use crate::run::support::{
    Scripted, TestGovernor, harness_with, model, prompt, text_reply, titled_session, wait_idle,
};

fn second() -> ModelSpec {
    ModelSpec {
        id: "second-model".to_owned(),
        name: "Second model".to_owned(),
        ..model()
    }
}

async fn model_sent(default_model: Option<&str>, settings: Option<&str>) -> String {
    let governor = Arc::new(TestGovernor {
        more_models: vec![second()],
        default_model: default_model.map(str::to_owned),
        ..TestGovernor::default()
    });
    let transport = Arc::new(Scripted::with(vec![(200, text_reply("Hello there"))]));
    let harness = harness_with(governor, Arc::clone(&transport), settings);
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();
    harness
        .engine
        .prompt(prompt(&harness, &id, "Hello", Delivery::Steer))
        .await
        .unwrap();
    wait_idle(&mut events, &id).await;
    harness.engine.shutdown().await;
    let requests = transport.requests();
    requests[0]["model"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn the_instance_default_decides_when_nothing_else_names_a_model() {
    assert_eq!(model_sent(Some("second-model"), None).await, "second-model");
}

#[tokio::test]
async fn a_default_not_on_offer_falls_back_to_the_first_model() {
    assert_eq!(model_sent(Some("absent-model"), None).await, "test-model");
}

#[tokio::test]
async fn without_a_default_the_first_model_on_offer_runs() {
    assert_eq!(model_sent(None, None).await, "test-model");
}

#[tokio::test]
async fn the_users_settings_model_outranks_the_instance_default() {
    let settings = r#"{"model": "test-model"}"#;
    assert_eq!(
        model_sent(Some("second-model"), Some(settings)).await,
        "test-model"
    );
}
