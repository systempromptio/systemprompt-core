//! iOS: a Unix socket in the data root inside the app container. A socket
//! address holds 104 bytes, as on macOS.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub(super) type Endpoint = super::unix::SocketEndpoint<104>;
