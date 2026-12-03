//! The relay link: routes, pacing and close codes, and the trait a host
//! implements.
//!
//! The host owns the WebSocket (with the `Authorization` header its runtime
//! lets it set); this crate only needs binary messages in and out.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;

use crate::error::RemoteResult;

pub const RELAY_BASE_PATH: &str = "/api/v1/relay";
pub const PEER_HEADER: &str = "x-relay-peer";

/// Which relay socket an end opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayEnd {
    Desktop,
    Device,
}

impl RelayEnd {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Device => "device",
        }
    }
}

// Why: plain ws follows plain http, which callers allow on loopback only.
pub fn relay_url(instance: &str, end: RelayEnd) -> String {
    let base = instance.trim_end_matches('/');
    let base = base
        .strip_prefix("http")
        .map_or_else(|| base.to_owned(), |rest| format!("ws{rest}"));
    format!("{base}{RELAY_BASE_PATH}/{}", end.as_str())
}

/// How the relay closed a socket, and what the end does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayClose {
    Normal,
    RateLimited,
    Lifetime,
    Shutdown,
    Revoked,
    Other(u16),
}

impl RelayClose {
    pub const fn from_code(code: u16) -> Self {
        match code {
            1000 => Self::Normal,
            1008 => Self::RateLimited,
            4000 => Self::Lifetime,
            1012 => Self::Shutdown,
            4003 => Self::Revoked,
            other => Self::Other(other),
        }
    }

    pub const fn redial_now(self) -> bool {
        matches!(self, Self::Lifetime | Self::Shutdown)
    }
}

/// The send budget: two token buckets, envelopes and bytes, below the relay's
/// limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    pub rate: f64,
    pub burst: f64,
    pub bytes_per_second: f64,
    pub byte_burst: f64,
}

pub const DEFAULT_PACE: Pace = Pace {
    rate: 400.0,
    burst: 800.0,
    bytes_per_second: 6.0 * 1024.0 * 1024.0,
    byte_burst: 12.0 * 1024.0 * 1024.0,
};

/// Paces sends in order: refilled by elapsed time, it says when the next one
/// may go.
#[derive(Debug, Clone, Copy)]
pub struct Pacer {
    limits: Pace,
    envelopes: f64,
    bytes: f64,
    at: u64,
}

impl Pacer {
    pub const fn new(limits: Pace, now: u64) -> Self {
        Self {
            limits,
            envelopes: limits.burst,
            bytes: limits.byte_burst,
            at: now,
        }
    }

    fn refill(&mut self, now: u64) {
        let elapsed = now.saturating_sub(self.at) as f64 / 1000.0;
        self.at = now.max(self.at);
        self.envelopes = self
            .limits
            .rate
            .mul_add(elapsed, self.envelopes)
            .min(self.limits.burst);
        self.bytes = self
            .limits
            .bytes_per_second
            .mul_add(elapsed, self.bytes)
            .min(self.limits.byte_burst);
    }

    // Why: Ok spends the budget and the message goes now; Err is the milliseconds
    // to wait before asking again.
    pub fn admit(&mut self, length: usize, now: u64) -> Result<(), u64> {
        self.refill(now);
        let length = length as f64;
        if self.envelopes >= 1.0 && self.bytes >= length {
            self.envelopes -= 1.0;
            self.bytes -= length;
            return Ok(());
        }
        let wait = ((1.0 - self.envelopes) / self.limits.rate)
            .max((length - self.bytes) / self.limits.bytes_per_second);
        Err((wait * 1000.0).ceil().max(1.0) as u64)
    }
}

/// The host's relay socket: one binary message per envelope or relay message.
pub trait RelayLink: Send {
    fn send(&mut self, bytes: Vec<u8>) -> impl Future<Output = RemoteResult<()>> + Send;
    // Why: fails with `Closed` (reason `relay:<code>`) once the socket has closed.
    fn receive(&mut self) -> impl Future<Output = RemoteResult<Vec<u8>>> + Send;
}
