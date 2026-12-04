//! Peer ids: their hex text form and their JSON string.

use systemprompt_remote_wire::{PEER_ID_LENGTH, PeerId};

#[test]
fn a_peer_id_round_trips_through_32_lowercase_hex_digits() {
    let peer = PeerId::from_bytes([0xab; PEER_ID_LENGTH]);
    let text = peer.to_hex();
    assert_eq!(text, "ab".repeat(PEER_ID_LENGTH));
    assert_eq!(PeerId::parse_hex(&text), Some(peer));
    assert_eq!(peer.to_string(), text);
    assert_eq!(format!("{peer:?}"), format!("PeerId({text})"));
}

#[test]
fn a_peer_id_refuses_text_of_another_length_or_alphabet() {
    assert_eq!(PeerId::parse_hex(&"a".repeat(31)), None);
    assert_eq!(PeerId::parse_hex(&"a".repeat(33)), None);
    assert_eq!(PeerId::parse_hex(&"g".repeat(32)), None);
    assert_eq!(PeerId::parse_hex(&format!("+{}", "a".repeat(31))), None);
    assert_eq!(PeerId::from_slice(&[1; 15]), None);
}

#[test]
fn a_peer_id_is_a_json_hex_string() {
    let peer = PeerId::from_bytes([1; PEER_ID_LENGTH]);
    let json = serde_json::to_string(&peer).unwrap();
    assert_eq!(json, format!("\"{}\"", "01".repeat(PEER_ID_LENGTH)));
    assert_eq!(serde_json::from_str::<PeerId>(&json).unwrap(), peer);
    assert!(serde_json::from_str::<PeerId>("\"01\"").is_err());
}
