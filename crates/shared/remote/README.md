# systemprompt-remote

The remote-control wire protocol (`relay-protocol.md`). A phone and a desktop each hold one WebSocket to the
instance's relay; everything they say to each other is end-to-end encrypted
with Noise, and the relay routes opaque bytes.

The crate is client-linkable: no server, no sqlx, no network and no async
runtime. The relay links only `systemprompt-remote-wire`, the wire both sides
read. Everything is a pure state machine, or a future over a trait the host
implements (`session::Wire`, `socket::RelayLink`, `desktop::DesktopLines`).

| Module | What it holds |
| ------ | ------------- |
| `envelope`, `relay` | The 37-byte relay envelope; a desktop's classification of relay messages (the layouts, presence, control messages and `PeerId` are `systemprompt-remote-wire`'s) |
| `frame` | The padded 20-byte-header frame, five ciphertext buckets |
| `keys`, `pairing` | X25519 keys, the peer id of a key, fingerprints, the pairing QR under the host's `RemoteProtocol` scheme |
| `noise` | `Noise_XX` and `Noise_IK` (`25519_ChaChaPoly_SHA256`) on `snow` |
| `session` | Sequencing, the replay window, resume, rekeying; the pair, reconnect and accept handshakes |
| `mux` | HTTP and WebSocket streams with credit-based flow control |
| `peer` | A session and its streams over one connection at a time |
| `channel`, `phone`, `desktop` | Channel sequencing per end; the phone driver; the desktop demultiplexer |
| `socket`, `tokens` | Relay routes, pacing and close codes; used pairing tokens |

```rust
use systemprompt_remote::keys::KeyPair;
use systemprompt_remote::RemoteProtocol;
use systemprompt_remote::pairing::{Pairing, PairingRequest};

let desktop = KeyPair::generate()?;
let pairing = Pairing::create(PairingRequest {
    instance: "https://instance.example".to_owned(),
    desktop_key: desktop.public,
    now: 1_800_000_000_000,
    ttl_ms: 120_000,
    relay: None,
})?;
let protocol = RemoteProtocol::new(b"example-remote".to_vec(), "example://pair#");
let qr = pairing.encode(&protocol);
assert!(Pairing::parse(&qr, &protocol, 1_800_000_000_000).is_ok());
# Ok::<(), systemprompt_remote::RemoteError>(())
```
