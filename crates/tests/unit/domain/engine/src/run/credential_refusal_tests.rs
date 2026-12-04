//! Only the instance refusing the session token is worth a new token. A
//! provider refusing the instance's own credential, typed or as a bare 401
//! from an older gateway, fails the run once: no resend, no backoff loop, and
//! the Governor never hears a session refusal.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use systemprompt_engine::run::Answer;
use systemprompt_models::session::run::Delivery;
use systemprompt_models::session::{MessageError, MessageErrorKind, MessageWithParts};

use crate::run::support::{
    Scripted, TestGovernor, harness, prompt, text_reply, titled_session, wait_idle,
};

const PROVIDER_REFUSED: &str = r#"{"type":"error","error":{"type":"upstream_credential_refused","error_key":"upstream_credential_refused","message":"The instance's model provider refused its credential; an operator must correct it","provider":"anthropic","model":"test-model","upstream_status":401}}"#;

const BARE_401: &str =
    r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;

async fn one_turn(reply: (u16, &str)) -> (Arc<TestGovernor>, Arc<Scripted>, Vec<MessageWithParts>) {
    let governor = Arc::new(TestGovernor {
        retry_on: Some(Answer::SessionRefused),
        ..TestGovernor::default()
    });
    let transport = Arc::new(Scripted::with(vec![
        (reply.0, reply.1.to_owned()),
        (200, text_reply("must never be sent")),
    ]));
    let harness = harness(
        Arc::<TestGovernor>::clone(&governor),
        Arc::clone(&transport),
    );
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();
    harness
        .engine
        .prompt(prompt(&harness, &id, "Hello", Delivery::Steer))
        .await
        .unwrap();
    wait_idle(&mut events, &id).await;
    let messages = harness.engine.messages(&id).await.unwrap();
    harness.engine.shutdown().await;
    (governor, transport, messages)
}

fn step_error(messages: &[MessageWithParts]) -> MessageError {
    messages[1]
        .message
        .as_assistant()
        .and_then(|assistant| assistant.error.clone())
        .expect("the step must fail with a recorded error")
}

#[tokio::test]
async fn a_typed_provider_credential_refusal_fails_the_run_without_a_new_token() {
    let (governor, transport, messages) = one_turn((502, PROVIDER_REFUSED)).await;

    assert_eq!(*governor.responses.lock(), vec![(Answer::Status(502), 1)]);
    assert_eq!(governor.authorized.load(Ordering::SeqCst), 1);
    assert_eq!(transport.requests().len(), 1, "never resent or backed off");
    let error = step_error(&messages);
    assert_eq!(error.kind, MessageErrorKind::Api);
    assert_eq!(error.status, Some(502));
    assert!(!error.retryable);
    assert!(
        error.message.contains(
            "the instance's model provider refused its credential (anthropic, model test-model)"
        ),
        "{}",
        error.message
    );
}

#[tokio::test]
async fn a_401_without_the_gateways_key_is_never_a_session_refusal() {
    let (governor, transport, messages) = one_turn((401, BARE_401)).await;

    assert_eq!(*governor.responses.lock(), vec![(Answer::Status(401), 1)]);
    assert_eq!(transport.requests().len(), 1);
    let error = step_error(&messages);
    assert_eq!(error.kind, MessageErrorKind::Api);
    assert!(!error.retryable);
    assert!(
        error
            .message
            .contains("the instance's model provider refused its credential"),
        "{}",
        error.message
    );
}
