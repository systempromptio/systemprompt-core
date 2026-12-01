//! The instance's refusals of a session upload come back as the engine's
//! typed refusals, and a failure to get an answer as unreachable.

use systemprompt_device::client::{ClientError, SessionRefusal};
use systemprompt_engine::run::publish::{IngestError, PublishRefusal};
use systemprompt_harness::device_sessions::{ingest_error, refusal_of};
use systemprompt_models::sessions::{PublishAck, SessionCursor};

fn refused(status: u16, key: Option<&str>) -> SessionRefusal {
    SessionRefusal {
        status,
        error_key: key.map(str::to_owned),
    }
}

#[test]
fn each_named_refusal_maps_to_its_publish_refusal() {
    assert_eq!(
        refusal_of(&refused(403, Some("publish_not_admitted"))),
        PublishRefusal::NotAdmitted
    );
    assert_eq!(
        refusal_of(&refused(403, Some("publish_not_owner"))),
        PublishRefusal::NotOwner
    );
    assert_eq!(
        refusal_of(&refused(409, Some("publish_gap"))),
        PublishRefusal::Gap { acknowledged: None }
    );
    assert_eq!(
        refusal_of(&refused(400, Some("publish_unopened"))),
        PublishRefusal::Unopened
    );
    assert_eq!(
        refusal_of(&refused(403, Some("device_required"))),
        PublishRefusal::Stalled
    );
    assert_eq!(refusal_of(&refused(409, None)), PublishRefusal::Stalled);
}

#[test]
fn an_answer_is_the_ack_a_refusal_is_refused_and_no_answer_is_unreachable() {
    let ack = PublishAck {
        acknowledged: Some(SessionCursor(3)),
    };
    assert_eq!(ingest_error(Ok(Ok(ack))).unwrap(), ack);
    assert!(matches!(
        ingest_error(Ok(Err(refused(403, Some("publish_not_owner"))))),
        Err(IngestError::Refused(PublishRefusal::NotOwner))
    ));
    assert!(matches!(
        ingest_error(Err(ClientError::InvalidInput { what: "offline" })),
        Err(IngestError::Unreachable { .. })
    ));
}
