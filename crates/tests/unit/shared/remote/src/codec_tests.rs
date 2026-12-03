//! Frames, envelopes, base64url, presence and control messages.

use proptest::prelude::*;
use systemprompt_remote::bytes::{from_base64url, to_base64url};
use systemprompt_remote::envelope::{ENVELOPE_HEADER_LENGTH, ENVELOPE_MAX_LENGTH, Envelope};
use systemprompt_remote::frame::{
    FRAME_BUCKETS, FRAME_MAX_LENGTH, FRAME_MAX_PAYLOAD, Frame, FrameFlags, FrameKind,
};
use systemprompt_remote::ids::PeerId;
use systemprompt_remote::relay::{
    ControlMessage, Presence, PresenceEvent, RelayControl, RelayInbound, RelayMessageKind,
    classify, message_kind,
};
use systemprompt_remote::{MalformedPart, RemoteError};

fn frame() -> impl Strategy<Value = Frame> {
    (
        0usize..9,
        0u8..16,
        any::<u32>(),
        1u32..,
        any::<u32>(),
        proptest::collection::vec(any::<u8>(), 0..5000),
    )
        .prop_map(|(kind, bits, stream, seq, ack, payload)| {
            let kind = FrameKind::ALL[kind];
            let flags = [
                FrameFlags::FIN,
                FrameFlags::TEXT,
                FrameFlags::MORE,
                FrameFlags::REKEY,
            ]
            .iter()
            .enumerate()
            .filter(|(index, _)| bits & (1 << index) != 0)
            .fold(FrameFlags::NONE, |all, (_, flag)| all.with(*flag));
            let seq = if kind.is_unsequenced() { 0 } else { seq };
            Frame {
                kind,
                flags,
                stream,
                seq,
                ack,
                payload,
            }
        })
}

fn message(bytes: &[u8]) -> String {
    match Frame::decode(bytes).unwrap_err() {
        RemoteError::Malformed {
            what: MalformedPart::Frame,
            message,
        } => message,
        other => panic!("unexpected {other:?}"),
    }
}

fn data(length: usize) -> Frame {
    Frame {
        kind: FrameKind::Data,
        flags: FrameFlags::NONE,
        stream: 1,
        seq: 1,
        ack: 0,
        payload: vec![0; length],
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn frames_round_trip_every_field(value in frame()) {
        prop_assert_eq!(Frame::decode(&value.encode()).unwrap(), value);
    }

    #[test]
    fn arbitrary_bytes_never_panic_and_only_canonical_encodings_decode(
        input in prop_oneof![
            proptest::collection::vec(any::<u8>(), 0..300),
            (0usize..5).prop_flat_map(|index| proptest::collection::vec(any::<u8>(), FRAME_BUCKETS[index])),
        ]
    ) {
        if let Ok(decoded) = Frame::decode(&input) {
            prop_assert_eq!(decoded.encode(), input);
        }
    }

    #[test]
    fn any_single_byte_change_decodes_to_something_else_or_fails(value in frame(), at in any::<usize>(), delta in 1u8..=255) {
        let mut bytes = value.encode();
        let index = at % bytes.len();
        bytes[index] = bytes[index].wrapping_add(delta);
        if let Ok(decoded) = Frame::decode(&bytes) {
            prop_assert_ne!(decoded, value);
        }
    }

    #[test]
    fn envelopes_round_trip(seq in any::<u32>(), ciphertext in proptest::collection::vec(any::<u8>(), 1..2000)) {
        let envelope = Envelope { to: PeerId::from_bytes([1; 16]), from: PeerId::from_bytes([2; 16]), seq, ciphertext };
        prop_assert_eq!(Envelope::decode(&envelope.encode()).unwrap(), envelope);
    }

    #[test]
    fn arbitrary_envelope_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        let _ = Envelope::decode(&bytes);
        let _ = classify(&bytes);
    }

    #[test]
    fn base64url_round_trips_with_one_text_form(bytes in proptest::collection::vec(any::<u8>(), 0..100)) {
        let text = to_base64url(&bytes);
        prop_assert!(text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'));
        prop_assert_eq!(from_base64url(&text).unwrap(), bytes);
    }
}

#[test]
fn base64url_refuses_non_canonical_text() {
    assert_eq!(from_base64url("AB"), None);
    assert_eq!(from_base64url("A"), None);
    assert_eq!(from_base64url("AA=="), None);
    assert_eq!(from_base64url("+/"), None);
    assert_eq!(from_base64url("AA"), Some(vec![0]));
}

#[test]
fn frames_pad_to_five_buckets_only() {
    let sizes: Vec<usize> = [
        0,
        1,
        236,
        237,
        1004,
        1005,
        4076,
        16364,
        16365,
        FRAME_MAX_PAYLOAD,
    ]
    .into_iter()
    .map(|length| data(length).encode().len())
    .collect();
    assert_eq!(
        sizes,
        vec![
            256,
            256,
            256,
            1024,
            1024,
            4096,
            4096,
            16384,
            FRAME_MAX_LENGTH,
            FRAME_MAX_LENGTH
        ]
    );
    assert_eq!(FRAME_MAX_LENGTH, 65535 - 16);
}

#[test]
fn frames_refuse_each_broken_field() {
    let cases: [(usize, u8, &str); 6] = [
        (0, 2, "unknown frame version 2"),
        (1, 99, "unknown kind 99"),
        (2, 0x40, "unknown flags"),
        (3, 1, "reserved byte is set"),
        (16, 0xff, "payload longer than the frame"),
        (255, 1, "padding is not zero"),
    ];
    for (at, value, expected) in cases {
        let mut bytes = data(3).encode();
        bytes[at] = value;
        assert_eq!(message(&bytes), expected);
    }
    assert_eq!(message(&[0; 300]), "size is not a padding bucket");
    let ack = Frame {
        kind: FrameKind::Ack,
        flags: FrameFlags::NONE,
        stream: 0,
        seq: 5,
        ack: 0,
        payload: vec![],
    };
    assert_eq!(
        message(&ack.encode()),
        "sequence number does not fit the kind"
    );
    let mut padded = data(3).encode();
    padded.resize(1024, 0);
    assert_eq!(message(&padded), "padded past its bucket");
}

#[test]
fn envelopes_refuse_unknown_versions_and_bad_sizes() {
    let mut bytes = Envelope {
        to: PeerId::from_bytes([1; 16]),
        from: PeerId::from_bytes([2; 16]),
        seq: 0,
        ciphertext: vec![0; 10],
    }
    .encode();
    bytes[0] = 9;
    let failure = |input: &[u8]| match Envelope::decode(input).unwrap_err() {
        RemoteError::Malformed {
            what: MalformedPart::Envelope,
            message,
        } => message,
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(failure(&bytes), "unknown envelope version 9");
    assert_eq!(failure(&vec![1; ENVELOPE_HEADER_LENGTH]), "too short");
    assert_eq!(failure(&vec![1; ENVELOPE_MAX_LENGTH + 1]), "too long");
}

#[test]
fn presence_is_read_by_byte_zero_and_nothing_else() {
    let to = PeerId::from_bytes([1; 16]);
    let phone = PeerId::from_bytes([2; 16]);
    let bytes = Presence {
        to,
        phone,
        event: PresenceEvent::Disconnected,
    }
    .encode();
    assert_eq!(bytes.len(), 34);
    assert_eq!(message_kind(&bytes), RelayMessageKind::RelayControl);
    assert_eq!(
        Presence::decode(&bytes),
        Some(Presence {
            to,
            phone,
            event: PresenceEvent::Disconnected
        })
    );
    let connected = Presence {
        to,
        phone,
        event: PresenceEvent::Connected,
    }
    .encode();
    assert_eq!(
        Presence::decode(&connected).unwrap().event,
        PresenceEvent::Connected
    );
    let mut odd = bytes.clone();
    odd[33] = 3;
    assert_eq!(Presence::decode(&odd), None);
    assert_eq!(Presence::decode(&bytes[..33]), None);
    assert_eq!(message_kind(&[1]), RelayMessageKind::Envelope);
    assert_eq!(message_kind(&[2]), RelayMessageKind::Ignored);
}

#[test]
fn control_messages_keep_every_key_and_refuse_what_is_not_one() {
    let to = PeerId::from_bytes([1; 16]);
    let hint = RelayControl {
        to,
        message: ControlMessage::new("routines.changed"),
    }
    .encode();
    assert_eq!(Presence::decode(&hint), None);
    assert_eq!(
        RelayControl::decode(&hint).unwrap().message,
        ControlMessage::new("routines.changed")
    );
    let mut rest = serde_json::Map::new();
    rest.insert(
        "chat".to_owned(),
        serde_json::Value::String("c1".to_owned()),
    );
    let chats = ControlMessage {
        t: "chats.changed".to_owned(),
        rest,
    };
    let encoded = RelayControl {
        to,
        message: chats.clone(),
    }
    .encode();
    assert_eq!(
        std::str::from_utf8(&encoded[17..]).unwrap(),
        r#"{"t":"chats.changed","chat":"c1"}"#
    );
    assert_eq!(RelayControl::decode(&encoded).unwrap().message, chats);
    let short = RelayControl {
        to,
        message: ControlMessage::new("x.changed"),
    }
    .encode();
    assert_eq!(short.len(), 34);
    assert_eq!(Presence::decode(&short), None);
    assert!(matches!(classify(&short), RelayInbound::Control(_)));
    let raw = |body: &[u8]| [&[0xff][..], &[1; 16], body].concat();
    assert_eq!(RelayControl::decode(&raw(b"not json")), None);
    assert_eq!(RelayControl::decode(&raw(br#"{"t":1}"#)), None);
    assert_eq!(RelayControl::decode(&raw(b"[]")), None);
    assert_eq!(RelayControl::decode(&raw(&[0xc3])), None);
    assert_eq!(RelayControl::decode(&raw(&[])), None);
    let presence = Presence {
        to,
        phone: PeerId::from_bytes([2; 16]),
        event: PresenceEvent::Connected,
    }
    .encode();
    assert_eq!(RelayControl::decode(&presence), None);
    assert!(matches!(classify(&presence), RelayInbound::Presence(_)));
}
