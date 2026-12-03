//! Per-connection rate limit: a token bucket for envelopes and one for bytes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Instant;

use crate::config::RelayRate;

#[derive(Debug, Clone, Copy)]
struct Bucket {
    capacity: f64,
    tokens: f64,
    refill_per_second: f64,
}

impl Bucket {
    const fn new(capacity: f64, refill_per_second: f64) -> Self {
        Self {
            capacity,
            tokens: capacity,
            refill_per_second,
        }
    }

    const fn refill(&mut self, elapsed_seconds: f64) {
        self.tokens = elapsed_seconds
            .mul_add(self.refill_per_second, self.tokens)
            .min(self.capacity);
    }
}

/// The envelope and byte buckets of one tunnel.
#[derive(Debug, Clone, Copy)]
pub struct RelayRateLimiter {
    envelopes: Bucket,
    bytes: Bucket,
    last: Instant,
}

impl RelayRateLimiter {
    #[must_use]
    pub const fn new(limit: &RelayRate, now: Instant) -> Self {
        Self {
            envelopes: Bucket::new(limit.message_burst, limit.messages_per_second),
            bytes: Bucket::new(limit.byte_burst, limit.bytes_per_second),
            last: now,
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "an envelope is at most 64 KiB, exact in an f64"
    )]
    pub fn admit(&mut self, len: usize, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.envelopes.refill(elapsed);
        self.bytes.refill(elapsed);
        let size = len as f64;
        if self.envelopes.tokens < 1.0 || self.bytes.tokens < size {
            return false;
        }
        self.envelopes.tokens -= 1.0;
        self.bytes.tokens -= size;
        true
    }
}
