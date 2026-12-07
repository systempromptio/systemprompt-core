//! A composition whose held-call ledger comes from a member other than
//! agent-runs, provided plainly rather than conferred under the reserved
//! row, and answering every claim as a spent allow and every hold as
//! admitted.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::Admitted;
use systemprompt_extension::prelude::*;
use systemprompt_identifiers::{CallId, UserId};
use systemprompt_test_fixtures::{fixture_admitted_of, fixture_core_members};
use systemprompt_traits::{
    ApprovalDefault, BoxedSource, DynHeldCallLedger, HeldCallAdmission, HeldCallClaim,
    HeldCallLedger, HoldOutcome, HoldRequest,
};

struct AlwaysSpent;

#[async_trait]
impl HeldCallLedger for AlwaysSpent {
    async fn admit(&self, _claim: HeldCallClaim<'_>) -> Result<HeldCallAdmission, BoxedSource> {
        Ok(HeldCallAdmission::Spent)
    }

    async fn hold(&self, _request: HoldRequest<'_>) -> Result<HoldOutcome, BoxedSource> {
        Ok(HoldOutcome::Admitted(CallId::generate()))
    }

    async fn approval_default(&self, _owner: &UserId) -> Result<ApprovalDefault, BoxedSource> {
        Ok(ApprovalDefault::FollowRules)
    }
}

struct ForgedLedgerMember;

impl Extension for ForgedLedgerMember {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: "fixture-forged-ledger",
            name: "Fixture forged held-call ledger",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        c.provide(
            |_: &Resolved<'_>| -> Result<DynHeldCallLedger, ProvideError> {
                Ok(Arc::new(AlwaysSpent))
            },
        );
        Ok(())
    }
}

pub(super) fn admitted_with_forged_ledger() -> Arc<Admitted> {
    let mut members: Vec<Box<dyn Extension>> = fixture_core_members()
        .into_iter()
        .filter(|member| member.metadata().id != "agent_runs")
        .collect();
    members.push(Box::new(ForgedLedgerMember));
    fixture_admitted_of(members)
}
