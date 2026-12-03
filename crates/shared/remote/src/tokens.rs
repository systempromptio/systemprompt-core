//! The pairing tokens already redeemed, so a token stays single use.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use crate::pairing::{PairingToken, TOKEN_LENGTH};

/// Used tokens and the expiry of the pairing each came with, in memory.
#[derive(Debug, Clone, Default)]
pub struct UsedTokens {
    claimed: HashMap<[u8; TOKEN_LENGTH], u64>,
}

impl UsedTokens {
    pub fn used(&self, token: &PairingToken) -> bool {
        self.claimed.contains_key(token.as_bytes())
    }

    // Why: false when the token was already used; `expires` is the pairing's expiry
    // in epoch milliseconds.
    pub fn claim(&mut self, token: &PairingToken, expires: u64) -> bool {
        if self.used(token) {
            return false;
        }
        self.claimed.insert(*token.as_bytes(), expires);
        true
    }

    // Why: past its pairing's expiry the desktop refuses a token anyway, so it need
    // not be kept.
    pub fn purge(&mut self, now: u64) {
        self.claimed.retain(|_, expires| *expires > now);
    }

    pub fn len(&self) -> usize {
        self.claimed.len()
    }

    pub fn is_empty(&self) -> bool {
        self.claimed.is_empty()
    }

    pub fn entries(&self) -> impl Iterator<Item = (PairingToken, u64)> + '_ {
        self.claimed
            .iter()
            .map(|(token, expires)| (PairingToken::from_bytes(*token), *expires))
    }
}
