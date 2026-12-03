//! Wall-clock time for pairing expiry and device timestamps, injected so the
//! expiry rules can be exercised without waiting.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt::Debug;

use chrono::{DateTime, Utc};

/// The relay's source of the current time.
pub trait RelayClock: Send + Sync + Debug {
    fn now(&self) -> DateTime<Utc>;
}

/// The system clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct RelaySystemClock;

impl RelayClock for RelaySystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}
