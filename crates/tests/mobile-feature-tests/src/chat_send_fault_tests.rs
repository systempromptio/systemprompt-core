use systemprompt_client::{LimitRefusal, ProtocolFailure, Refusal};
use systemprompt_harness::client::chat::SendFault;
use systemprompt_harness::client::core::Fault;
use systemprompt_mobile::{ChatSendFault, FeatureFault};
use systemprompt_models::sessions::{
    REMOTE_NODE_AT_LIMIT, REMOTE_NOT_RUNNING, REMOTE_OTHER_NODE, REMOTE_USER_AT_LIMIT,
};

fn refusal(status: u16, error_key: &str) -> Refusal {
    Refusal {
        status,
        error_key: Some(error_key.to_owned()),
    }
}

fn limited(status: u16, error_key: &str) -> SendFault {
    SendFault::Refused(Fault::Limit(LimitRefusal::Instance(refusal(
        status, error_key,
    ))))
}

fn unexpected(status: u16, error_key: &str) -> SendFault {
    SendFault::Refused(Fault::Protocol(ProtocolFailure::UnexpectedStatus(refusal(
        status, error_key,
    ))))
}

#[test]
fn each_remote_refusal_reads_as_its_own_variant() {
    assert_eq!(
        ChatSendFault::from(&limited(429, REMOTE_USER_AT_LIMIT)),
        ChatSendFault::RemoteUserAtLimit
    );
    assert_eq!(
        ChatSendFault::from(&limited(429, REMOTE_NODE_AT_LIMIT)),
        ChatSendFault::RemoteNodeAtLimit
    );
    assert_eq!(
        ChatSendFault::from(&unexpected(409, REMOTE_NOT_RUNNING)),
        ChatSendFault::RemoteNotRunning
    );
    assert_eq!(
        ChatSendFault::from(&unexpected(503, REMOTE_OTHER_NODE)),
        ChatSendFault::RemoteOtherNode
    );
}

#[test]
fn another_refusal_stays_a_generic_refusal() {
    assert!(matches!(
        ChatSendFault::from(&limited(429, "rate_limited")),
        ChatSendFault::Refused {
            fault: FeatureFault::Limit { .. }
        }
    ));
    assert!(matches!(
        ChatSendFault::from(&unexpected(409, REMOTE_USER_AT_LIMIT)),
        ChatSendFault::Refused {
            fault: FeatureFault::Protocol { status: Some(409) }
        }
    ));
    assert_eq!(ChatSendFault::from(&SendFault::Empty), ChatSendFault::Empty);
}
