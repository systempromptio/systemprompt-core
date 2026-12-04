//! Channel lines, the desktop router and the relay socket helpers.

use systemprompt_remote::RemoteError;
use systemprompt_remote::channel::{ChannelLine, LineEnd, LineVerdict};
use systemprompt_remote::desktop::{DesktopRouter, LineTake, Routed, RouterLimits};
use systemprompt_remote::envelope::Envelope;
use systemprompt_remote::socket::{DEFAULT_PACE, Pace, Pacer, RelayClose, RelayEnd, relay_url};
use systemprompt_remote_wire::ids::PeerId;
use systemprompt_remote_wire::relay::{ControlMessage, Presence, PresenceEvent, RelayControl};

const DESKTOP: PeerId = PeerId::from_bytes([1; 16]);
const PHONE: PeerId = PeerId::from_bytes([2; 16]);

fn envelope(seq: u32, body: u8) -> Envelope {
    Envelope {
        to: DESKTOP,
        from: PHONE,
        seq,
        ciphertext: vec![body],
    }
}

#[test]
fn a_phone_line_delivers_in_order_and_skips_or_fails_the_rest() {
    let mut line = ChannelLine::new(PHONE, DESKTOP, LineEnd::Phone);
    let incoming = |seq| Envelope {
        to: PHONE,
        from: DESKTOP,
        seq,
        ciphertext: vec![seq as u8],
    };
    let stranger = Envelope {
        to: PHONE,
        from: PeerId::from_bytes([9; 16]),
        seq: 0,
        ciphertext: vec![0],
    };
    assert_eq!(line.accept(stranger), LineVerdict::Skip);
    assert_eq!(line.accept(incoming(0)), LineVerdict::Deliver(vec![0]));
    assert_eq!(line.accept(incoming(5)), LineVerdict::Skip);
    assert_eq!(line.reject(), None);
    assert_eq!(
        line.accept(incoming(1)),
        LineVerdict::Fail(RemoteError::Replay {
            expected: 0,
            found: 1
        })
    );
    let mut settled = ChannelLine::new(PHONE, DESKTOP, LineEnd::Phone);
    settled.settle();
    assert_eq!(settled.accept(incoming(0)), LineVerdict::Deliver(vec![0]));
    assert_eq!(settled.accept(incoming(0)), LineVerdict::Skip);
    assert_eq!(
        settled.accept(incoming(3)),
        LineVerdict::Fail(RemoteError::Replay {
            expected: 1,
            found: 3
        })
    );
    let sealed = Envelope::decode(&settled.seal(vec![7])).unwrap();
    assert_eq!((sealed.to, sealed.from, sealed.seq), (DESKTOP, PHONE, 0));
    assert_eq!(Envelope::decode(&settled.seal(vec![8])).unwrap().seq, 1);
}

#[test]
fn a_desktop_line_forwards_what_it_cannot_use_until_it_settles() {
    let mut line = ChannelLine::new(DESKTOP, PHONE, LineEnd::Desktop);
    assert_eq!(line.accept(envelope(0, 0)), LineVerdict::Deliver(vec![0]));
    assert_eq!(
        line.accept(envelope(4, 4)),
        LineVerdict::Forward(envelope(4, 4))
    );
    assert_eq!(line.accept(envelope(1, 1)), LineVerdict::Deliver(vec![1]));
    assert_eq!(line.reject(), Some(envelope(1, 1)));
    assert_eq!(line.accept(envelope(1, 9)), LineVerdict::Deliver(vec![9]));
    line.settle();
    assert_eq!(line.reject(), None);
    assert_eq!(
        line.accept(envelope(7, 7)),
        LineVerdict::Fail(RemoteError::Replay {
            expected: 2,
            found: 7
        })
    );
}

#[test]
fn the_router_reports_presence_and_control_addressed_to_it_only() {
    let mut router = DesktopRouter::new(DESKTOP, RouterLimits::default());
    let presence = Presence {
        to: DESKTOP,
        phone: PHONE,
        event: PresenceEvent::Connected,
    }
    .encode();
    assert_eq!(
        router.route(&presence),
        Routed::Presence {
            phone: PHONE,
            online: true
        }
    );
    let hint = RelayControl {
        to: DESKTOP,
        message: ControlMessage::new("routines.changed"),
    }
    .encode();
    assert_eq!(
        router.route(&hint),
        Routed::Control(ControlMessage::new("routines.changed"))
    );
    let other = RelayControl {
        to: PeerId::from_bytes([9; 16]),
        message: ControlMessage::new("x"),
    }
    .encode();
    assert_eq!(router.route(&other), Routed::Ignored);
    assert_eq!(router.route(&[0xff, 1, 1]), Routed::Ignored);
    assert_eq!(router.route(&[3, 0, 0]), Routed::Ignored);
    assert_eq!(router.route(&envelope(3, 3).encode()), Routed::Ignored);
}

#[test]
fn a_new_channel_runs_beside_the_live_one_and_replaces_it_once_authenticated() {
    let mut router = DesktopRouter::new(DESKTOP, RouterLimits::default());
    let Routed::Opened { line: live, phone } = router.route(&envelope(0, 0).encode()) else {
        panic!("not opened")
    };
    assert_eq!(phone, PHONE);
    assert_eq!(router.take(live).take, LineTake::Message(vec![0]));
    assert_eq!(router.take(live).take, LineTake::Empty);
    assert_eq!(router.authenticated(live).replaced, None);
    assert_eq!(router.handshakes(), 0);
    assert!(router.is_settled(live));
    assert_eq!(
        router.route(&envelope(1, 1).encode()),
        Routed::Queued { line: live }
    );
    let Routed::Opened { line: fresh, .. } = router.route(&envelope(0, 10).encode()) else {
        panic!("not opened")
    };
    assert_eq!(
        router.route(&envelope(2, 2).encode()),
        Routed::Queued { line: fresh }
    );
    assert_eq!(router.take(fresh).take, LineTake::Message(vec![10]));
    let taken = router.take(fresh);
    assert_eq!((taken.take, taken.woken), (LineTake::Empty, vec![live]));
    assert_eq!(router.take(live).take, LineTake::Message(vec![1]));
    assert_eq!(router.take(live).take, LineTake::Message(vec![2]));
    let switched = router.authenticated(fresh);
    assert_eq!(switched.replaced, Some(live));
    assert_eq!(
        router.take(live).take,
        LineTake::Failed(RemoteError::closed("replaced"))
    );
    router.remove(live);
    assert_eq!(
        router.take(live).take,
        LineTake::Failed(RemoteError::closed("gone"))
    );
    assert!(router.seal(fresh, vec![1]).is_some());
    assert!(router.is_idle(fresh));
}

#[test]
fn a_refused_channel_hands_what_it_could_not_authenticate_to_the_live_one() {
    let mut router = DesktopRouter::new(DESKTOP, RouterLimits::default());
    let Routed::Opened { line: live, .. } = router.route(&envelope(0, 0).encode()) else {
        panic!("not opened")
    };
    router.take(live);
    router.authenticated(live);
    let Routed::Opened { line: replay, .. } = router.route(&envelope(0, 0).encode()) else {
        panic!("not opened")
    };
    router.route(&envelope(1, 1).encode());
    router.route(&envelope(2, 2).encode());
    assert_eq!(router.take(replay).take, LineTake::Message(vec![0]));
    assert_eq!(router.take(replay).take, LineTake::Message(vec![1]));
    assert_eq!(router.reject(replay), vec![live]);
    let woken = router.handshake_failed(replay);
    assert_eq!(woken, vec![live]);
    assert_eq!(router.take(live).take, LineTake::Message(vec![1]));
    assert_eq!(router.take(live).take, LineTake::Message(vec![2]));
    assert_eq!(router.handshakes(), 0);
}

#[test]
fn handshakes_and_queues_are_bounded() {
    let limits = RouterLimits {
        max_handshakes: 2,
        max_pending_per_phone: 4,
        queue_length: 2,
    };
    let mut router = DesktopRouter::new(DESKTOP, limits);
    assert!(matches!(
        router.route(&envelope(0, 0).encode()),
        Routed::Opened { .. }
    ));
    let Routed::Opened { line, .. } = router.route(&envelope(0, 1).encode()) else {
        panic!("not opened")
    };
    assert_eq!(router.route(&envelope(0, 2).encode()), Routed::Ignored);
    assert_eq!(
        router.route(&envelope(1, 1).encode()),
        Routed::Queued { line }
    );
    assert_eq!(
        router.route(&envelope(2, 2).encode()),
        Routed::Overflowed { line }
    );
    assert_eq!(
        router.take(line).take,
        LineTake::Failed(RemoteError::closed("overflow"))
    );
    let failed = router.link_failed(&RemoteError::closed("relay:1012"));
    assert_eq!(failed.len(), 2);
}

#[test]
fn relay_urls_close_codes_and_pacing_follow_the_protocol() {
    assert_eq!(
        relay_url("https://ai.example.test/", RelayEnd::Desktop),
        "wss://ai.example.test/api/v1/relay/desktop"
    );
    assert_eq!(
        relay_url("http://127.0.0.1:8080", RelayEnd::Device),
        "ws://127.0.0.1:8080/api/v1/relay/device"
    );
    assert!(RelayClose::from_code(4000).redial_now());
    assert!(RelayClose::from_code(1012).redial_now());
    assert_eq!(RelayClose::from_code(4003), RelayClose::Revoked);
    assert_eq!(RelayClose::from_code(1008), RelayClose::RateLimited);
    assert!(!RelayClose::from_code(4321).redial_now());
    assert_eq!(DEFAULT_PACE.rate, 400.0);
    let mut pacer = Pacer::new(
        Pace {
            rate: 2.0,
            burst: 2.0,
            bytes_per_second: 1000.0,
            byte_burst: 1000.0,
        },
        0,
    );
    assert_eq!(pacer.admit(10, 0), Ok(()));
    assert_eq!(pacer.admit(10, 0), Ok(()));
    assert_eq!(pacer.admit(10, 0), Err(500));
    assert_eq!(pacer.admit(10, 500), Ok(()));
    assert_eq!(pacer.admit(2000, 10_000), Err(1000));
}
