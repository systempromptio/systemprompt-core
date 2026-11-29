//! One session's sandbox policy and the widenings approved for it.
//!
//! A sandbox denial becomes a [`WidenPolicyRequest`] for the session that hit
//! it. Once approved (the approval itself travels elsewhere), the request is
//! applied here: only to the session it names, and only within the
//! instance's ceiling. The policy the session started from is kept, so what
//! was widened stays visible.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{CallId, ContextId};
use systemprompt_models::sessions::{PolicyWidening, WidenPolicyRequest};

use super::{Exceeds, InstanceSandboxCeiling, SandboxPolicy};
use crate::environment::error::SandboxDenial;

/// The request a denial raises, for the session and call that hit it.
#[must_use]
pub fn widening_request(
    denial: &SandboxDenial,
    context_id: ContextId,
    call_id: CallId,
) -> WidenPolicyRequest {
    WidenPolicyRequest {
        context_id,
        call_id,
        widening: denial.needed.clone(),
    }
}

/// Why an approved widening was not applied. Nothing was added.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WideningRefused {
    #[error(transparent)]
    Exceeds(#[from] Exceeds),
    #[error("the widening names session {requested}, not this session {session}")]
    OtherSession {
        session: ContextId,
        requested: ContextId,
    },
}

/// The sandbox policy of one session: where it started and what has been
/// granted on top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSandboxPolicy {
    context_id: ContextId,
    initial: SandboxPolicy,
    current: SandboxPolicy,
    granted: Vec<PolicyWidening>,
}

impl SessionSandboxPolicy {
    #[must_use]
    pub fn new(context_id: ContextId, policy: SandboxPolicy) -> Self {
        Self {
            context_id,
            current: policy.clone(),
            initial: policy,
            granted: Vec::new(),
        }
    }

    #[must_use]
    pub const fn context_id(&self) -> &ContextId {
        &self.context_id
    }

    #[must_use]
    pub const fn initial(&self) -> &SandboxPolicy {
        &self.initial
    }

    #[must_use]
    pub const fn current(&self) -> &SandboxPolicy {
        &self.current
    }

    #[must_use]
    pub fn granted(&self) -> &[PolicyWidening] {
        &self.granted
    }

    /// Applies an approved request to this session's policy only.
    pub fn apply(
        &mut self,
        request: &WidenPolicyRequest,
        ceiling: &InstanceSandboxCeiling,
    ) -> Result<(), WideningRefused> {
        if request.context_id != self.context_id {
            return Err(WideningRefused::OtherSession {
                session: self.context_id.clone(),
                requested: request.context_id.clone(),
            });
        }
        self.current = self.current.widen(&request.widening, ceiling)?;
        self.granted.push(request.widening.clone());
        Ok(())
    }
}
