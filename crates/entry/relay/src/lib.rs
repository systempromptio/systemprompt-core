//! `systemprompt-relay-entry`: the relay's routes, sockets and the phone's
//! sign-in.
//!
//! - [`paths`]: the route paths, shared by the server and the clients.
//! - [`wire`]: the request and response bodies, lossless both ways.
//! - [`state`]: [`RelayHttpState`], what every route shares.
//! - [`auth`]: who is on a socket or a request.
//! - [`accounts`]: who may hold a device, asked of the users domain.
//! - [`http`], [`ws`], [`mobile`]: the handlers.
//! - [`mount`], [`extension`]: the route set and the `relay-http` member.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod accounts;
pub mod auth;
pub mod error;
pub mod extension;
pub mod http;
pub mod mobile;
pub mod mount;
pub mod paths;
pub mod state;
pub mod wire;
pub mod ws;

pub use error::RelayHttpError;
pub use extension::RelayHttpExtension;
pub use mount::{relay_router, relay_routes};
pub use state::{RelayHttpState, RelayHttpStateBuilder};
