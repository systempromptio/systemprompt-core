//! [`HeldCalls`]: the approval service as the MCP proxy's
//! [`HeldCallLedger`], provided sealed under the reserved `held-call-ledger`
//! conferral row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::prelude::{ProvideError, Resolved};
use systemprompt_traits::{
    BoxedSource, DynHeldCallLedger, HeldCallAdmission, HeldCallClaim, HeldCallLedger,
};

use super::ApprovalService;

/// The held calls of the instance's sessions, consulted by the MCP proxy for
/// a remote role's `tools/call`.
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
}

#[async_trait]
impl HeldCallLedger for HeldCalls {
    async fn admit(&self, claim: HeldCallClaim<'_>) -> Result<HeldCallAdmission, BoxedSource> {
        self.approvals
            .admit_held(&claim)
            .await
            .map_err(|error| -> BoxedSource { Box::new(error) })
    }
}
