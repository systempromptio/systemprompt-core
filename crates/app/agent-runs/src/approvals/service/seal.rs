//! [`DecisionSealer`]: the keyed seal the approval decider puts on an allow
//! and every spend verifies.
//!
//! The seal is HMAC-SHA-256 over every column that decides what an allow
//! admits: the call id, the decision (`status`, so a single allow cannot be
//! read as a session grant), the requester, the session that holds the call,
//! the managed MCP server and tool, the held input's digest, the approver,
//! the decision time and the end of the allow's window. Each text field is
//! written as its length (four bytes, big-endian) and its bytes, an absent
//! one as the length `0xFFFFFFFF` alone, and each timestamp as its
//! microseconds (eight bytes, big-endian), so no two field lists encode
//! alike. The key is derived from the deployment's `encryption_master_key`
//! for the `agent_runs` member under its own label. Only a process holding
//! that key can seal, so a row a writer with database access edits without
//! the key (its decision, its target or its holder) does not verify and is
//! not spent. A host that does not hold the key holds a withheld sealer: it
//! records no allow and verifies no seal.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_extension::prelude::Resolved;
use systemprompt_governance::policy::ApprovalStatus;
use systemprompt_identifiers::{CallId, ContextId, ExtensionId, McpServerId, McpToolName, UserId};
use systemprompt_security::at_rest::{MasterKey, hmac_sha256};
use systemprompt_traits::SecretStore;

const SEAL_LABEL: &[u8] = b"systemprompt.approval-decision-seal.v2";
const ABSENT: u32 = u32::MAX;
const SEAL_MEMBER: &str = "agent_runs";

/// The keyed sealer of recorded allows.
#[derive(Clone)]
pub struct DecisionSealer {
    key: Option<Arc<[u8; 32]>>,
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
    pub status: ApprovalStatus,
    pub requested_by: &'a UserId,
    pub context_id: Option<&'a ContextId>,
    pub server: Option<&'a McpServerId>,
    pub tool: Option<&'a McpToolName>,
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
        Self {
            key: key.map(Arc::new),
        }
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
        let key: &[u8; 32] = self.key.as_deref()?;
        hmac_sha256(key, &message(input)?)
            .inspect_err(|error| tracing::warn!(%error, "the decision seal could not be computed"))
            .ok()
            .map(hex::encode)
    }

    pub(super) fn verifies(&self, input: &SealInput<'_>, seal: &str) -> bool {
        self.seal(input)
            .is_some_and(|expected| same_bytes(expected.as_bytes(), seal.as_bytes()))
    }
}

fn message(input: &SealInput<'_>) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(512);
    put(&mut out, Some(input.call_id.as_str()))?;
    put(&mut out, Some(input.status.as_str()))?;
    put(&mut out, Some(input.requested_by.as_str()))?;
    put(&mut out, input.context_id.map(ContextId::as_str))?;
    put(&mut out, input.server.map(McpServerId::as_str))?;
    put(&mut out, input.tool.map(McpToolName::as_str))?;
    put(&mut out, Some(input.args_digest))?;
    put(&mut out, Some(input.approver.as_str()))?;
    out.extend_from_slice(&input.decided_at.timestamp_micros().to_be_bytes());
    out.extend_from_slice(&input.admits_until.timestamp_micros().to_be_bytes());
    Some(out)
}

fn put(out: &mut Vec<u8>, field: Option<&str>) -> Option<()> {
    match field {
        Some(text) => {
            let len = u32::try_from(text.len())
                .ok()
                .filter(|len| *len != ABSENT)?;
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(text.as_bytes());
        },
        None => out.extend_from_slice(&ABSENT.to_be_bytes()),
    }
    Some(())
}

fn same_bytes(expected: &[u8], presented: &[u8]) -> bool {
    expected.len() == presented.len()
        && expected
            .iter()
            .zip(presented)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}
