use systemprompt_identifiers::UserId;
use systemprompt_relay::audit::{
    ConnectionStats, RelayAuditEvent, RelayAuditSink, TracingRelayAudit,
};
use systemprompt_relay::ids::{PairingId, PeerKind, RelayDeviceId};

#[test]
fn every_event_has_a_name_and_the_tracing_sink_takes_each() {
    let user = UserId::try_new("alice").expect("a user id");
    let device = RelayDeviceId::generate();
    let pairing = PairingId::generate();
    let events = [
        RelayAuditEvent::PairingCreated {
            user: user.clone(),
            pairing,
        },
        RelayAuditEvent::Pair {
            user: user.clone(),
            pairing,
            device,
        },
        RelayAuditEvent::Connect {
            user: user.clone(),
            device,
            kind: PeerKind::Phone,
        },
        RelayAuditEvent::Disconnect {
            user: user.clone(),
            device,
            kind: PeerKind::Phone,
            reason: "revoked",
            stats: ConnectionStats {
                envelopes_in: 1,
                envelopes_out: 2,
                duration_ms: 3,
            },
        },
        RelayAuditEvent::Revoke { user, device },
    ];
    let names: Vec<&str> = events.iter().map(RelayAuditEvent::name).collect();
    assert_eq!(
        names,
        ["pairing_created", "pair", "connect", "disconnect", "revoke"]
    );
    for event in &events {
        TracingRelayAudit.record(event);
    }
}
