//! [`DecisionSealer`]: the keyed seal the approval decider puts on an allow
//! and every spend verifies.
//!
//! The seal is HMAC-SHA-256 over the call id, the held input's digest, the
//! approver, the decision time and the end of the allow's window (each
//! timestamp in microseconds), joined by NUL, under a key derived from the
//! deployment's `encryption_master_key` for the `agent_runs` member under its
//! own label. Only a process holding that key can seal, so a row a writer
//! with database access set to an allow without the key does not verify and
//! is not spent. A host that does not hold the key holds a withheld sealer:
//! it records no allow and verifies no seal.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_extension::prelude::Resolved;
use systemprompt_identifiers::{CallId, ExtensionId, UserId};
use systemprompt_security::at_rest::{MasterKey, hmac_sha256};
use systemprompt_traits::SecretStore;

const SEAL_LABEL: &[u8] = b"systemprompt.approval-decision-seal.v1";
const SEAL_MEMBER: &str = "agent_runs";

/// The keyed sealer of recorded allows.
#[derive(Clone)]
pub struct DecisionSealer {
    key: Option<[u8; 32]>,
}

impl std::fmt::Debug for DecisionSealer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DecisionSealer")
            .field("key_held", &self.key.is_some())
            .finish()
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct SealInput<'a> {
    pub call_id: &'a CallId,
    pub args_digest: &'a str,
    pub approver: &'a UserId,
    pub decided_at: DateTime<Utc>,
    pub admits_until: DateTime<Utc>,
}

impl DecisionSealer {
    #[must_use]
    pub fn from_store(store: &dyn SecretStore) -> Self {
        let key = MasterKey::from_store(store)
            .inspect_err(|error| {
                tracing::warn!(%error, "no encryption master key; allows cannot be sealed here");
            })
            .ok()
            .and_then(|master| {
                master
                    .derive(SEAL_LABEL, &ExtensionId::new(SEAL_MEMBER))
                    .inspect_err(|error| {
                        tracing::warn!(%error, "the decision seal key could not be derived");
                    })
                    .ok()
            });
        Self { key }
    }

    #[must_use]
    pub fn provide(r: &Resolved<'_>) -> Self {
        r.optional::<Arc<dyn SecretStore>>()
            .map_or_else(Self::withheld, |store| Self::from_store(&*store))
    }

    #[must_use]
    pub const fn withheld() -> Self {
        Self { key: None }
    }

    pub(super) fn seal(&self, input: &SealInput<'_>) -> Option<String> {
        let key = self.key.as_ref()?;
        hmac_sha256(key, &message(input))
            .inspect_err(|error| tracing::warn!(%error, "the decision seal could not be computed"))
            .ok()
            .map(hex::encode)
    }

    pub(super) fn verifies(&self, input: &SealInput<'_>, seal: &str) -> bool {
        self.seal(input)
            .is_some_and(|expected| same_bytes(expected.as_bytes(), seal.as_bytes()))
    }
}

fn message(input: &SealInput<'_>) -> Vec<u8> {
    format!(
        "{}\0{}\0{}\0{}\0{}",
        input.call_id.as_str(),
        input.args_digest,
        input.approver.as_str(),
        input.decided_at.timestamp_micros(),
        input.admits_until.timestamp_micros(),
    )
    .into_bytes()
}

fn same_bytes(expected: &[u8], presented: &[u8]) -> bool {
    expected.len() == presented.len()
        && expected
            .iter()
            .zip(presented)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}
