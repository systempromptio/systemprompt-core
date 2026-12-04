//! The relay's presence and control messages.

use systemprompt_remote_wire::ids::PeerId;
use systemprompt_remote_wire::relay::{
    ControlMessage, Presence, PresenceEvent, RelayControl, RelayMessageKind, message_kind,
};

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
}
