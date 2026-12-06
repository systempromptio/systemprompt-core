//! Session handshakes, ordering, resume, the replay window and rekeying.

use std::sync::Mutex;
use systemprompt_remote::frame::{FrameFlags, FrameKind, Outgoing};
use systemprompt_remote::ids::RemoteSessionId;
use systemprompt_remote::keys::{KeyPair, PublicKey};
use systemprompt_remote::pairing::{Pairing, PairingRequest, PairingToken, ShownPairing};
use systemprompt_remote::session::{
    AcceptPolicy, Accepted, PairInput, ReconnectInput, Session, SessionOptions, accept, pair,
    reconnect,
};
use systemprompt_remote::{PairingRejection, RemoteError, RemoteProtocol};

use super::support::{NOW, fixture_protocol, key, transports, wires};

fn data(text: &str) -> Outgoing {
    Outgoing::new(
        FrameKind::Data,
        1,
        FrameFlags::NONE,
        text.as_bytes().to_vec(),
    )
}

fn ack() -> Outgoing {
    Outgoing::session(FrameKind::Ack, Vec::new())
}

fn sessions(options: SessionOptions) -> (Session, Session) {
    let remote = key().public;
    (
        Session::new(RemoteSessionId::new("s"), remote, options),
        Session::new(RemoteSessionId::new("s"), remote, options),
    )
}

fn attach(a: &mut Session, b: &mut Session, peer_received: u32) -> Vec<Vec<u8>> {
    let (ta, tb) = transports();
    let resend = a.attach(ta, peer_received, NOW, false).unwrap();
    b.attach(tb, 0, NOW, false).unwrap();
    resend
}

struct Desk {
    shown: Mutex<Option<ShownPairing>>,
    claimed: Mutex<Vec<PairingToken>>,
    devices: Vec<PublicKey>,
    live: Option<(RemoteSessionId, u32)>,
}

impl Desk {
    fn new(shown: Option<ShownPairing>) -> Self {
        Self {
            shown: Mutex::new(shown),
            claimed: Mutex::new(Vec::new()),
            devices: Vec::new(),
            live: None,
        }
    }
}

impl AcceptPolicy for Desk {
    fn protocol(&self) -> &RemoteProtocol {
        fixture_protocol()
    }
    fn pairing(&self) -> Option<ShownPairing> {
        self.shown.lock().unwrap().clone()
    }
    fn used(&self, token: &PairingToken) -> bool {
        self.claimed.lock().unwrap().contains(token)
    }
    fn claim(&self, token: &PairingToken) -> bool {
        let mut claimed = self.claimed.lock().unwrap();
        if claimed.contains(token) {
            return false;
        }
        claimed.push(token.clone());
        true
    }
    fn device(&self, phone: &PublicKey) -> bool {
        self.devices.contains(phone)
    }
    fn session(&self, id: &RemoteSessionId, _phone: &PublicKey) -> Option<u32> {
        self.live
            .as_ref()
            .filter(|(live, _)| live == id)
            .map(|(_, received)| *received)
    }
    fn now(&self) -> u64 {
        NOW
    }
}

fn issued(desktop: &KeyPair) -> Pairing {
    Pairing::create(PairingRequest {
        instance: "https://ai.example.test".to_owned(),
        desktop_key: desktop.public,
        now: NOW,
        ttl_ms: 60_000,
        relay: None,
    })
    .unwrap()
}

async fn run_pairing(
    desk: Desk,
    desktop: KeyPair,
    pairing: Pairing,
    versions: Option<Vec<u32>>,
) -> (
    Result<Session, RemoteError>,
    Option<Result<Accepted, RemoteError>>,
) {
    let (mut phone_wire, mut desktop_wire) = wires();
    let phone = key();
    let awaits_desktop = pairing.desktop_key == desktop.public;
    let desktop_side = tokio::spawn(async move {
        let first = desktop_wire.next().await;
        accept(
            &mut desktop_wire,
            &first,
            &desktop,
            &desk,
            SessionOptions::default(),
        )
        .await
    });
    let input = PairInput {
        protocol: fixture_protocol(),
        static_key: &phone,
        pairing: &pairing,
        now: NOW,
        options: SessionOptions::default(),
        versions,
    };
    let phone_result = pair(&mut phone_wire, input).await;
    let desktop_result = if awaits_desktop {
        Some(desktop_side.await.unwrap())
    } else {
        None
    };
    (phone_result, desktop_result)
}

#[tokio::test]
async fn pairing_over_xx_gives_both_sides_the_session_and_each_others_key() {
    let desktop = key();
    let pairing = issued(&desktop);
    let desk = Desk::new(Some(pairing.shown()));
    let (phone, accepted) = run_pairing(desk, desktop.clone(), pairing, None).await;
    let phone = phone.unwrap();
    let Accepted::Paired {
        session,
        phone: phone_key,
    } = accepted.unwrap().unwrap()
    else {
        panic!("not paired")
    };
    assert_eq!(phone.id(), session.id());
    assert!(session.id().is_canonical());
    assert_eq!(phone.remote_static(), desktop.public);
    assert_eq!(session.remote_static(), phone_key);
}

#[tokio::test]
async fn the_phone_refuses_a_desktop_whose_key_is_not_the_qrs() {
    let desktop = key();
    let other = key().public;
    let mut pairing = issued(&desktop);
    let desk = Desk::new(Some(pairing.shown()));
    pairing.desktop_key = other;
    let (phone, _) = run_pairing(desk, desktop, pairing, None).await;
    match phone.unwrap_err() {
        RemoteError::KeyMismatch { expected, .. } => {
            assert_eq!(expected, Some(other.fingerprint()))
        },
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn refused_pairings_are_refused_on_both_sides() {
    let cases: Vec<(&str, PairingRejection)> = vec![
        ("token", PairingRejection::Token),
        ("expired", PairingRejection::Expired),
        ("cancelled", PairingRejection::Cancelled),
        ("replaced", PairingRejection::Token),
        ("used", PairingRejection::Used),
    ];
    for (case, reason) in cases {
        let desktop = key();
        let mut pairing = issued(&desktop);
        let desk = Desk::new(Some(pairing.shown()));
        match case {
            "token" => pairing.token = PairingToken::from_bytes([7; 32]),
            "expired" => {
                *desk.shown.lock().unwrap() = Some(ShownPairing {
                    token: pairing.token.clone(),
                    expires: NOW - 1,
                })
            },
            "cancelled" => *desk.shown.lock().unwrap() = None,
            "replaced" => *desk.shown.lock().unwrap() = Some(issued(&desktop).shown()),
            _ => desk.claimed.lock().unwrap().push(pairing.token.clone()),
        }
        let (phone, accepted) = run_pairing(desk, desktop, pairing, None).await;
        let expected = RemoteError::PairingRejected { reason };
        assert_eq!(phone.unwrap_err(), expected, "{case}");
        assert_eq!(accepted.unwrap().unwrap_err(), expected, "{case}");
    }
}

#[tokio::test]
async fn an_unknown_major_version_closes_incompatible_on_both_sides() {
    let desktop = key();
    let pairing = issued(&desktop);
    let desk = Desk::new(Some(pairing.shown()));
    let (phone, accepted) = run_pairing(desk, desktop, pairing, Some(vec![2, 3])).await;
    assert_eq!(
        accepted.unwrap().unwrap_err(),
        RemoteError::Incompatible {
            supported: "1".to_owned(),
            found: "2,3".to_owned()
        }
    );
    assert_eq!(
        phone.unwrap_err(),
        RemoteError::Incompatible {
            supported: "1".to_owned(),
            found: "1".to_owned()
        }
    );
}

async fn run_reconnect(
    desk: Desk,
    desktop: KeyPair,
    phone: KeyPair,
    resume: Option<(RemoteSessionId, u32)>,
) -> (
    Result<systemprompt_remote::session::Established, RemoteError>,
    Result<Accepted, RemoteError>,
) {
    let (mut phone_wire, mut desktop_wire) = wires();
    let desktop_key = desktop.public;
    let desktop_side = tokio::spawn(async move {
        let first = desktop_wire.next().await;
        let accepted = accept(
            &mut desktop_wire,
            &first,
            &desktop,
            &desk,
            SessionOptions::default(),
        )
        .await;
        (accepted, desktop_wire)
    });
    let resume = resume.map(
        |(session, received)| systemprompt_remote::session::ResumeRequest { session, received },
    );
    let input = ReconnectInput {
        protocol: fixture_protocol(),
        static_key: &phone,
        desktop_key,
        resume,
        versions: None,
    };
    let mut established = reconnect(&mut phone_wire, input).await;
    if let Ok(done) = established {
        let mut session = done.new_session(SessionOptions::default());
        let peer_received = done.peer_received;
        let resumed = done.resumed;
        let confirm = done.attach(&mut session, NOW).unwrap();
        for bytes in confirm {
            use systemprompt_remote::session::Wire;
            phone_wire.send(bytes).await.unwrap();
        }
        established = Err(RemoteError::closed(format!(
            "attached {peer_received} {resumed}"
        )));
    }
    drop(phone_wire);
    let (accepted, wire) = desktop_side.await.unwrap();
    drop(wire);
    (established, accepted)
}

#[tokio::test]
async fn a_reconnect_from_an_unpaired_device_is_refused_on_both_sides() {
    let (phone, accepted) = run_reconnect(Desk::new(None), key(), key(), None).await;
    assert!(matches!(
        accepted.unwrap_err(),
        RemoteError::KeyMismatch { expected: None, .. }
    ));
    assert_eq!(
        phone.unwrap_err(),
        RemoteError::KeyMismatch {
            expected: None,
            found: "this device".to_owned()
        }
    );
}

#[tokio::test]
async fn a_known_device_reconnects_and_resumes_after_its_confirming_ack() {
    let phone = key();
    let mut desk = Desk::new(None);
    desk.devices.push(phone.public);
    desk.live = Some((RemoteSessionId::new("AAAAAAAAAAAAAAAAAAAAAA"), 0));
    let resume = Some((RemoteSessionId::new("AAAAAAAAAAAAAAAAAAAAAA"), 2));
    let (outcome, accepted) = run_reconnect(desk, key(), phone.clone(), resume).await;
    assert_eq!(outcome.unwrap_err(), RemoteError::closed("attached 0 true"));
    let Accepted::Reconnected(established) = accepted.unwrap() else {
        panic!("not a reconnect")
    };
    assert!(established.resumed);
    assert_eq!(established.peer_received, 2);
    assert_eq!(established.remote_static, phone.public);
    assert_eq!(established.session_id.as_str(), "AAAAAAAAAAAAAAAAAAAAAA");
}

#[tokio::test]
async fn a_reconnect_to_a_session_the_desktop_lost_fails_to_resume() {
    let phone = key();
    let mut desk = Desk::new(None);
    desk.devices.push(phone.public);
    let resume = Some((RemoteSessionId::new("gone"), 2));
    let (outcome, accepted) = run_reconnect(desk, key(), phone, resume).await;
    assert_eq!(accepted.unwrap_err(), RemoteError::closed("gone"));
    assert_eq!(
        outcome.unwrap_err(),
        RemoteError::resume_failed("the desktop no longer holds the session")
    );
}

#[test]
fn delivers_in_order_drops_resent_duplicates_and_refuses_a_gap() {
    let (mut a, mut b) = sessions(SessionOptions::default());
    attach(&mut a, &mut b, 0);
    for text in ["one", "two", "three"] {
        let sealed = a.send(data(text), NOW).unwrap().unwrap();
        assert_eq!(
            b.receive(&sealed).unwrap().unwrap().payload,
            text.as_bytes()
        );
    }
    assert_eq!(b.received(), 3);
    let resend = attach(&mut a, &mut b, 1);
    assert_eq!(resend.len(), 2);
    for sealed in resend {
        assert_eq!(b.receive(&sealed).unwrap(), None);
    }
    let four = b
        .receive(&a.send(data("four"), NOW).unwrap().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(four.seq, 4);
    attach(&mut a, &mut b, 4);
    assert!(a.send(data("five"), NOW).unwrap().is_some());
    a.send(data("six"), NOW).unwrap();
    let skipped = attach(&mut a, &mut b, 5);
    assert_eq!(
        b.receive(&skipped[0]).unwrap_err(),
        RemoteError::Replay {
            expected: 5,
            found: 6
        }
    );
}

#[test]
fn keeps_frames_sent_while_detached_for_the_next_connection() {
    let (mut a, mut b) = sessions(SessionOptions::default());
    assert_eq!(a.send(data("queued"), NOW).unwrap(), None);
    assert_eq!(
        a.send(Outgoing::session(FrameKind::Ping, Vec::new()), NOW)
            .unwrap(),
        None
    );
    let resend = attach(&mut a, &mut b, 0);
    assert_eq!(resend.len(), 1);
    assert_eq!(b.receive(&resend[0]).unwrap().unwrap().payload, b"queued");
    assert_eq!(b.receive(&[0; 40]).unwrap_err().tag(), "Decrypt");
    b.detach();
    assert_eq!(
        b.receive(&[0; 40]).unwrap_err(),
        RemoteError::closed("detached")
    );
}

#[test]
fn acks_release_the_bounded_replay_window() {
    let (mut a, mut b) = sessions(SessionOptions {
        window_frames: 4,
        ..SessionOptions::default()
    });
    attach(&mut a, &mut b, 0);
    let sealed: Vec<Vec<u8>> = ["1", "2", "3", "4"]
        .iter()
        .map(|text| a.send(data(text), NOW).unwrap().unwrap())
        .collect();
    assert!(!a.has_space());
    for message in &sealed {
        b.receive(message).unwrap();
    }
    assert!(b.ack_due());
    let reply = b.send(ack(), NOW).unwrap().unwrap();
    assert!(!b.ack_due());
    let frame = a.receive(&reply).unwrap().unwrap();
    assert_eq!((frame.kind, frame.ack), (FrameKind::Ack, 4));
    assert_eq!(a.pending(), 0);
    assert!(a.has_space());
}

#[test]
fn refuses_to_resume_from_a_point_the_window_lost_or_past_what_was_sent() {
    let (mut a, mut b) = sessions(SessionOptions::default());
    attach(&mut a, &mut b, 0);
    for text in ["1", "2", "3"] {
        b.receive(&a.send(data(text), NOW).unwrap().unwrap())
            .unwrap();
    }
    a.receive(&b.send(ack(), NOW).unwrap().unwrap()).unwrap();
    let (again, _) = transports();
    assert_eq!(
        a.attach(again, 1, NOW, false).unwrap_err().tag(),
        "ResumeFailed"
    );
    let (again, _) = transports();
    assert_eq!(
        a.attach(again, 9, NOW, false).unwrap_err().tag(),
        "ResumeFailed"
    );
}

#[test]
fn rekeys_in_step_by_message_count_and_by_time() {
    for options in [
        SessionOptions {
            rekey_messages: 3,
            ..SessionOptions::default()
        },
        SessionOptions {
            rekey_ms: 1_000,
            ..SessionOptions::default()
        },
    ] {
        let (mut a, mut b) = sessions(options);
        attach(&mut a, &mut b, 0);
        let mut rekeyed = 0;
        for index in 0..20u64 {
            let at = NOW + index * 600;
            let there = b
                .receive(&a.send(data(&format!("a{index}")), at).unwrap().unwrap())
                .unwrap()
                .unwrap();
            let back = a
                .receive(&b.send(data(&format!("b{index}")), at).unwrap().unwrap())
                .unwrap()
                .unwrap();
            assert_eq!(there.payload, format!("a{index}").into_bytes());
            assert_eq!(back.payload, format!("b{index}").into_bytes());
            rekeyed += usize::from(there.flags.contains(FrameFlags::REKEY));
        }
        assert!(rekeyed >= 5);
    }
}

#[test]
fn an_oversized_frame_and_an_ack_past_what_was_sent_are_malformed() {
    let (mut x, mut y) = sessions(SessionOptions::default());
    attach(&mut x, &mut y, 0);
    let huge = Outgoing::new(FrameKind::Data, 1, FrameFlags::NONE, vec![0; 70_000]);
    assert_eq!(x.send(huge, NOW).unwrap_err().tag(), "Malformed");
    y.receive(&x.send(data("x"), NOW).unwrap().unwrap())
        .unwrap();
    let mut z = Session::new(
        RemoteSessionId::new("s"),
        key().public,
        SessionOptions::default(),
    );
    assert!(!z.is_attached());
    let (tz, ty) = transports();
    z.attach(tz, 0, NOW, false).unwrap();
    y.attach(ty, 0, NOW, false).unwrap();
    let reply = y.send(ack(), NOW).unwrap().unwrap();
    assert_eq!(
        z.receive(&reply).unwrap_err(),
        RemoteError::malformed(
            systemprompt_remote::MalformedPart::Frame,
            "ack past what was sent"
        )
    );
}
