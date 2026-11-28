//! Android: a Unix socket in the data root inside the app container, which
//! only the app's own user can reach. A socket address holds 108 bytes there,
//! as on Linux. A second launch of an app is a new activity in the same
//! process, so the hand-off is rarely used, but the contract is the same.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub(super) type Endpoint = super::unix::SocketEndpoint<108>;
