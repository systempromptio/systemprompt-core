//! The install's place in a staged rollout.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use uuid::Uuid;

/// Where an install falls in a rollout: its id's last four bytes, big endian.
///
/// The bucket is the install id's last four bytes as an unsigned big-endian
/// integer, read over `u32::MAX` as a place in `[0, 1]`, so the same install
/// keeps its place across releases and an install inside 10% stays inside
/// 20%.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RolloutBucket(u32);

impl RolloutBucket {
    #[must_use]
    pub const fn from_install_id(id: &Uuid) -> Self {
        let [.., a, b, c, d] = *id.as_bytes();
        Self(u32::from_be_bytes([a, b, c, d]))
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let hyphenated = text.len() == 36
            && [8, 13, 18, 23]
                .iter()
                .all(|at| text.as_bytes().get(*at) == Some(&b'-'));
        if !hyphenated {
            return None;
        }
        Uuid::parse_str(text)
            .ok()
            .map(|id| Self::from_install_id(&id))
    }

    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    #[must_use]
    pub fn place(self) -> f64 {
        f64::from(self.0) / f64::from(u32::MAX)
    }

    #[must_use]
    pub fn within(self, percent: u8) -> bool {
        u64::from(self.0) * 100 < u64::from(percent) * u64::from(u32::MAX)
    }
}
