//! [`HeldCalls`]: the approval service as the MCP proxy's
//! [`HeldCallLedger`], provided sealed under the reserved `held-call-ledger`
//! conferral row, and as the document routes' [`DriveHeldWrites`] under the
//! reserved `drive-held-writes` row. It also answers the owner's approval
//! default, which the proxy reads before it forwards a call the governance
//! chain allowed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::prelude::{ProvideError, Resolved};
use systemprompt_identifiers::UserId;
use systemprompt_traits::{
    ApprovalDefault, BoxedSource, DriveHeldWrites, DynHeldCallLedger, HeldCallAdmission,
    HeldCallClaim, HeldCallLedger, HoldOutcome, HoldRequest,
};

use super::ApprovalService;

/// The held calls of the instance, consulted by the MCP proxy for a remote
/// role's `tools/call` and for the hold of a caller with no session.
#[derive(Debug, Clone)]
pub struct HeldCalls {
    approvals: ApprovalService,
}

impl HeldCalls {
    #[must_use]
    pub const fn new(approvals: ApprovalService) -> Self {
        Self { approvals }
    }

    pub fn provide(r: &Resolved<'_>) -> Result<DynHeldCallLedger, ProvideError> {
        Ok(Arc::new(Self::new(r.get::<ApprovalService>()?)))
    }

    pub fn provide_drive_writes(r: &Resolved<'_>) -> Result<DriveHeldWrites, ProvideError> {
        Ok(DriveHeldWrites::new(Self::provide(r)?))
    }
}

#[async_trait]
impl HeldCallLedger for HeldCalls {
    async fn admit(&self, claim: HeldCallClaim<'_>) -> Result<HeldCallAdmission, BoxedSource> {
        self.approvals
            .admit_held(&claim)
            .await
            .map_err(|error| -> BoxedSource { Box::new(error) })
    }

    async fn hold(&self, request: HoldRequest<'_>) -> Result<HoldOutcome, BoxedSource> {
        self.approvals
            .hold_for_caller(&request)
            .await
            .map_err(|error| -> BoxedSource { Box::new(error) })
    }

    async fn approval_default(&self, owner: &UserId) -> Result<ApprovalDefault, BoxedSource> {
        self.approvals
            .approval_default(owner)
            .await
            .map_err(|error| -> BoxedSource { Box::new(error) })
    }
}
