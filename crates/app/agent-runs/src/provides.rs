//! The agent-runs member's provide fns that build state over the pool the
//! kernel resolves.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_database::DbPool;
use systemprompt_extension::DynNotificationSink;
use systemprompt_extension::prelude::{ProvideError, Resolved};
use systemprompt_governance::policy::ApprovalRepository;
use systemprompt_users::UserRepository;

use crate::approvals::{ApprovalLinkRepository, ApprovalService, DecisionSealer};
use crate::sessions::SessionService;

pub(crate) fn approval_service(r: &Resolved<'_>) -> Result<ApprovalService, ProvideError> {
    let db = r.get::<DbPool>()?;
    Ok(ApprovalService::new(
        r.get::<SessionService>()?,
        ApprovalLinkRepository::new(&db),
        ApprovalRepository::new(db.write_pool().as_ref().clone()),
        Arc::new(UserRepository::new(&db)),
        r.optional::<DynNotificationSink>(),
    )
    .sealing_with(DecisionSealer::provide(r)))
}
