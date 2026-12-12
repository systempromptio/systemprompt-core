//! The bounds of a page fetch and the wire of the instance's fetch relay.
//!
//! One definition of the limits the engine's `fetch` tool applies on a
//! device and the instance applies when it fetches on a sandboxed role's
//! behalf, and the request and reply [`crate::ApiPaths::GATEWAY_FETCH`]
//! carries between them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const FETCH_DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

pub const FETCH_MAX_TIMEOUT: Duration = Duration::from_secs(120);

pub const FETCH_MAX_BYTES: usize = 5 * 1024 * 1024;

pub const FETCH_MAX_REDIRECTS: usize = 10;

/// One GET the instance makes for a caller: the URL, the `Accept` header it
/// sends and the seconds it waits, at most [`FETCH_MAX_TIMEOUT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelayedFetchRequest {
    pub url: String,
    pub accept: String,
    pub timeout_secs: u64,
}

/// How one relayed GET ended.
///
/// A page carries its status, its declared content type and its body in
/// standard base64; a redirect is handed back unfollowed with its raw
/// `Location`, so the caller asks about and relays each hop itself and the
/// instance checks every hop as a new destination. `Refused` is a destination
/// or a body the instance's policy does not admit; `Failed` is a request that
/// got no usable answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum RelayedFetchReply {
    Page {
        final_url: String,
        status: u16,
        content_type: String,
        body: String,
    },
    Redirect {
        location: String,
    },
    Refused {
        message: String,
    },
    Failed {
        message: String,
    },
}
