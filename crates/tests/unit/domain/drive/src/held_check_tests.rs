use std::sync::Arc;

use serde_json::{Value, json};
use systemprompt_device::client::SpClient;
use systemprompt_drive::{DriveClient, DriveError, NeededCapability};
use systemprompt_models::sessions::DriveWrite;

use crate::support::{DOC, FakeInstance, FakeResponse, StaticJwt, document_id, http};

const CHECK: &str = "/api/v1/documents/held-writes/check";
const UNREACHABLE: &str = "http://127.0.0.1:9";

fn held_trash() -> DriveWrite {
    DriveWrite::Trash {
        document_id: document_id(DOC),
    }
}

async fn check(reply: FakeResponse) -> (FakeInstance, Result<(), DriveError>) {
    let fake = FakeInstance::start(move |_| reply.clone()).await;
    let result = fake.drive().check_held_write(&held_trash()).await;
    (fake, result)
}

#[tokio::test]
async fn a_passed_check_allows_the_write_and_names_it() {
    let (fake, result) = check(FakeResponse::status(204)).await;
    result.unwrap();
    let sent = fake.last();
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.path(), CHECK);
    assert_eq!(sent.json(), serde_json::to_value(held_trash()).unwrap());
    assert!(sent.header("x-held-call").is_none());
}

#[tokio::test]
async fn a_refused_check_refuses_the_write() {
    let refusal = FakeResponse::json(403, &json!({ "error_key": "agent_forbidden" }));
    let (_fake, result) = check(refusal).await;
    assert!(matches!(
        result,
        Err(DriveError::AgentRefused {
            ref error_key,
            capability: NeededCapability::Person,
            ..
        }) if error_key == "agent_forbidden"
    ));
}

#[tokio::test]
async fn an_unexpected_answer_refuses_the_write() {
    let empty: Value = json!({});
    let (_fake, result) = check(FakeResponse::json(200, &empty)).await;
    assert!(result.is_err());
    let (_fake, result) = check(FakeResponse::status(503)).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn an_unreachable_instance_refuses_the_write() {
    let instance = SpClient::new(UNREACHABLE, http()).unwrap();
    let drive = DriveClient::new(&instance, http(), Arc::new(StaticJwt));
    assert!(drive.check_held_write(&held_trash()).await.is_err());
}
