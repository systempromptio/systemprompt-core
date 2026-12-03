//! The person's session is the host's alone: once the host has taken it,
//! nothing built from the extension context (the Drive's engine half and its
//! tools, any other extension's handles) can take it or find it, and without
//! a held session the host gets no person client.

use std::sync::Arc;

use systemprompt_device::accounts::PersonSessions;
use systemprompt_device::client::PersonUiClient;
use systemprompt_harness::extension::SpExtension;
use systemprompt_harness::members::drive::{DriveExtension, DriveHandle};
use systemprompt_harness::person::{PersonAbsent, PersonSession};
use systemprompt_identifiers::ClientId;

use super::support::{context, http};

fn person_ui() -> PersonUiClient {
    PersonUiClient {
        client_id: ClientId::new("desktop-ui"),
        redirect_uri: "http://127.0.0.1/person-ui/callback".to_owned(),
        scope: "user".to_owned(),
    }
}

#[tokio::test]
async fn the_tool_path_cannot_obtain_the_person_session() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path(), None);
    let host = PersonSession::take(&ctx.accounts, http(), person_ui());
    assert!(host.is_some());

    let drive = DriveExtension::default();
    drive.provide(&ctx);
    let engine = drive.engine(&ctx).unwrap();
    assert!(!engine.tools().is_empty());
    assert!(ctx.handles.contains::<DriveHandle>());

    assert!(!ctx.handles.contains::<PersonSession>());
    assert!(!ctx.handles.contains::<PersonSessions>());
    assert!(ctx.accounts.take_person_sessions(person_ui()).is_none());
    assert!(PersonSession::take(&ctx.accounts, http(), person_ui()).is_none());
    let cloned = Arc::new(ctx.clone());
    assert!(cloned.accounts.take_person_sessions(person_ui()).is_none());
}

#[tokio::test]
async fn without_a_held_session_the_host_gets_no_person_client() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(dir.path(), None);
    let host = PersonSession::take(&ctx.accounts, http(), person_ui()).unwrap();

    assert!(!host.is_held());
    assert!(matches!(host.client(), Err(PersonAbsent::NoActiveAccount)));
    assert!(matches!(host.drive(), Err(PersonAbsent::NoActiveAccount)));
}
