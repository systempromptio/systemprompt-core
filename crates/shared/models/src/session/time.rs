//! How long ago something happened, to the unit a page shows.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};

/// How long ago something happened, to the unit the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ago {
    JustNow,
    Minutes(u32),
    Hours(u32),
    Days(u32),
}

#[must_use]
pub fn ago(at: DateTime<Utc>, now: DateTime<Utc>) -> Ago {
    let seconds = (now - at).num_seconds().max(0);
    let whole = |value: i64| u32::try_from(value).unwrap_or(u32::MAX);
    match seconds {
        0..60 => Ago::JustNow,
        60..3_600 => Ago::Minutes(whole(seconds / 60)),
        3_600..86_400 => Ago::Hours(whole(seconds / 3_600)),
        _ => Ago::Days(whole(seconds / 86_400)),
    }
}
