//! Peers over a session: dispatch, acks, the replay window, resume and close.

use systemprompt_remote::RemoteError;
use systemprompt_remote::frame::{FrameFlags, FrameKind, Outgoing};
use systemprompt_remote::ids::RemoteSessionId;
use systemprompt_remote::mux::{MuxEvent, StreamHeaders};
use systemprompt_remote::peer::Peer;
use systemprompt_remote::session::{Session, SessionOptions};

use super::support::{NOW, key, transports};

fn peers(options: SessionOptions) -> (Peer, Peer) {
    let (ta, tb) = transports();
    let id = RemoteSessionId::new("s");
    let mut a = Session::new(id.clone(), key().public, options);
    let mut b = Session::new(id, key().public, options);
    a.attach(ta, 0, NOW, false).unwrap();
    b.attach(tb, 0, NOW, false).unwrap();
    let phone = Peer::new(a, true);
    let mut desktop = Peer::new(b, false);
    desktop.mux_mut().serve(true);
    (phone, desktop)
}

fn deliver_all(to: &mut Peer, sealed: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    sealed
        .iter()
        .flat_map(|bytes| to.deliver(bytes, NOW).unwrap())
        .collect()
}

fn events(peer: &mut Peer) -> Vec<MuxEvent> {
    std::iter::from_fn(|| peer.mux_mut().poll_event()).collect()
}

#[test]
fn a_request_and_its_answer_cross_two_peers() {
    let (mut phone, mut desktop) = peers(SessionOptions::default());
    assert!(phone.is_connected());
    assert_eq!(phone.generation(), 1);
    let stream = phone
        .mux_mut()
        .fetch("GET", "/v1/chats", StreamHeaders::new(), false)
        .unwrap();
    let sealed = phone.flush(NOW).unwrap();
    assert_eq!(sealed.len(), 1);
    assert!(deliver_all(&mut desktop, sealed).is_empty());
    assert!(matches!(
        &events(&mut desktop)[0],
        MuxEvent::Opened { stream: 1, .. }
    ));
    desktop
        .mux_mut()
        .respond(stream, 200, StreamHeaders::new())
        .unwrap();
    desktop.mux_mut().write(stream, b"[]").unwrap();
    desktop.mux_mut().finish(stream).unwrap();
    let answer = desktop.flush(NOW).unwrap();
    assert_eq!(answer.len(), 3);
    deliver_all(&mut phone, answer);
    let seen = events(&mut phone);
    assert!(matches!(&seen[0], MuxEvent::Head { head, .. } if head.status == 200));
    assert!(matches!(&seen[1], MuxEvent::Data { chunk, .. } if chunk.payload == b"[]"));
    assert!(phone.session().ack_due());
    let acks = phone.ack_if_due(NOW).unwrap();
    assert_eq!(acks.len(), 1);
    deliver_all(&mut desktop, acks);
    assert_eq!(desktop.session().pending(), 0);
}

#[test]
fn a_ping_is_answered_and_acks_go_out_when_overdue() {
    let (mut phone, mut desktop) = peers(SessionOptions {
        ack_every: 2,
        ..SessionOptions::default()
    });
    let ping = phone
        .write(Outgoing::session(FrameKind::Ping, b"hi".to_vec()), NOW)
        .unwrap();
    let pong = deliver_all(&mut desktop, ping);
    assert_eq!(pong.len(), 1);
    assert!(deliver_all(&mut phone, pong).is_empty());
    let mut sealed = Vec::new();
    for _ in 0..2 {
        phone
            .mux_mut()
            .fetch("GET", "/", StreamHeaders::new(), false)
            .unwrap();
    }
    sealed.extend(phone.flush(NOW).unwrap());
    let replies = deliver_all(&mut desktop, sealed);
    assert!(!replies.is_empty());
}

#[test]
fn a_full_replay_window_holds_data_but_never_control_frames() {
    let (mut phone, mut desktop) = peers(SessionOptions {
        window_frames: 2,
        ..SessionOptions::default()
    });
    let stream = phone
        .mux_mut()
        .fetch("POST", "/", StreamHeaders::new(), true)
        .unwrap();
    phone.mux_mut().write(stream, b"a").unwrap();
    phone.mux_mut().write(stream, b"b").unwrap();
    let first = phone.flush(NOW).unwrap();
    assert_eq!(first.len(), 2);
    assert_eq!(phone.held(), 1);
    phone.mux_mut().cancel(stream);
    let control = phone.flush(NOW).unwrap();
    assert_eq!(control.len(), 1);
    assert_eq!(phone.held(), 1);
    deliver_all(&mut desktop, first);
    let acks = desktop.ack_if_due(NOW).unwrap();
    assert_eq!(deliver_all(&mut phone, acks).len(), 1);
    assert_eq!(phone.held(), 0);
}

#[test]
fn a_resume_after_a_drop_resends_what_the_peer_missed_exactly_once() {
    let (mut phone, mut desktop) = peers(SessionOptions::default());
    let stream = phone
        .mux_mut()
        .fetch("GET", "/events", StreamHeaders::new(), false)
        .unwrap();
    deliver_all(&mut desktop, phone.flush(NOW).unwrap());
    events(&mut desktop);
    desktop
        .mux_mut()
        .respond(stream, 200, StreamHeaders::new())
        .unwrap();
    for event in ["e1", "e2", "e3"] {
        desktop.mux_mut().write(stream, event.as_bytes()).unwrap();
    }
    let lost = desktop.flush(NOW).unwrap();
    deliver_all(&mut phone, lost[..2].to_vec());
    assert!(phone.detach(phone.generation()));
    assert!(desktop.detach(desktop.generation()));
    assert!(!desktop.detach(desktop.generation()));
    desktop.mux_mut().write(stream, b"e4").unwrap();
    assert!(desktop.flush(NOW).unwrap().is_empty());
    let (tp, td) = transports();
    let received = phone.session().received();
    assert_eq!(received, 2);
    let established_phone = systemprompt_remote::session::Established {
        session_id: phone.session().id().clone(),
        remote_static: key().public,
        transport: tp,
        peer_received: desktop.session().received(),
        confirm: true,
        resumed: true,
    };
    let established_desktop = systemprompt_remote::session::Established {
        session_id: desktop.session().id().clone(),
        remote_static: key().public,
        transport: td,
        peer_received: received,
        confirm: false,
        resumed: true,
    };
    let (generation, to_desktop) = phone.attach(established_phone, NOW).unwrap();
    assert_eq!(generation, 2);
    let (_, to_phone) = desktop.attach(established_desktop, NOW).unwrap();
    assert_eq!(to_phone.len(), 3);
    deliver_all(&mut desktop, to_desktop);
    deliver_all(&mut phone, to_phone);
    let bytes: Vec<u8> = events(&mut phone)
        .into_iter()
        .filter_map(|event| match event {
            MuxEvent::Data { chunk, .. } => Some(chunk.payload),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(bytes, b"e1e2e3e4");
}

#[test]
fn closing_fails_the_peers_streams_with_the_reason() {
    let (mut phone, mut desktop) = peers(SessionOptions::default());
    let stream = phone
        .mux_mut()
        .fetch("GET", "/", StreamHeaders::new(), false)
        .unwrap();
    deliver_all(&mut desktop, phone.flush(NOW).unwrap());
    let close = desktop.close("revoked", NOW).unwrap();
    assert_eq!(desktop.closed(), Some(&RemoteError::closed("revoked")));
    assert!(!desktop.is_connected());
    assert!(desktop.close("again", NOW).unwrap().is_empty());
    deliver_all(&mut phone, close);
    assert_eq!(phone.closed(), Some(&RemoteError::closed("revoked")));
    assert!(events(&mut phone).iter().any(|event| matches!(event, MuxEvent::Failed { stream: s, error, .. } if *s == stream && *error == RemoteError::closed("revoked"))));
    assert_eq!(
        phone
            .write(Outgoing::session(FrameKind::Ping, Vec::new()), NOW)
            .unwrap_err(),
        RemoteError::closed("revoked")
    );
    let _ = FrameFlags::NONE;
}
