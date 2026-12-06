//! HTTP route modules for the API server.
//!
//! [`gateway`] builds the gateway surface the server mounts; [`services`]
//! holds the in-process services refresh handle composition routes receive
//! and the held-back block the health documents carry.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod gateway;
pub mod services;
