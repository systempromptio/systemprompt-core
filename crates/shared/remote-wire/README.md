# systemprompt-remote-wire

[![Crates.io](https://img.shields.io/crates/v/systemprompt-remote-wire.svg?style=flat-square)](https://crates.io/crates/systemprompt-remote-wire)
[![Docs.rs](https://img.shields.io/docsrs/systemprompt-remote-wire?style=flat-square)](https://docs.rs/systemprompt-remote-wire)
[![License: BSL-1.1](https://img.shields.io/badge/license-BSL--1.1-2b6cb0?style=flat-square)](https://github.com/systempromptio/systemprompt-core/blob/main/LICENSE)

What the remote-control relay and its clients both read (`relay-protocol.md`):
the relay envelope's layout and size bound, the relay's own presence and
control messages, and the peer id the relay routes by.

**Layer**: Shared. Part of the [systemprompt-core](https://github.com/systempromptio/systemprompt-core) workspace. Depends on no workspace crate; no cryptography, sessions or device code. The relay (`systemprompt-relay`) links it alone; the end-to-end channel (`systemprompt-remote`) builds on it.

## Installation

```toml
[dependencies]
systemprompt-remote-wire = "0.88"
```

## Module map

| Module | Contents |
|--------|----------|
| `envelope` | `ENVELOPE_VERSION`, `ENVELOPE_HEADER_LENGTH`, `MAX_MESSAGE` (the largest ciphertext) and `ENVELOPE_MAX_LENGTH` |
| `relay` | The relay's `0xFF` messages: `Presence` and `PresenceEvent`, `RelayControl` and `ControlMessage`, and `message_kind` |
| `ids` | `PeerId` and `PEER_ID_LENGTH` |
| `bytes` | `to_hex`, the peer id's text form |

```rust
use systemprompt_remote_wire::PeerId;
use systemprompt_remote_wire::relay::{Presence, PresenceEvent};

let presence = Presence {
    to: PeerId::from_bytes([1; 16]),
    phone: PeerId::from_bytes([2; 16]),
    event: PresenceEvent::Connected,
};
assert_eq!(Presence::decode(&presence.encode()), Some(presence));
```
