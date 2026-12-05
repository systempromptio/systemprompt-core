//! The agent-runs member's provide fns that build state over the pool the
//! kernel resolves.
//!
//! The schedule service is withheld on a host whose composition carries no
//! agent registry (the agent member disabled): no schedule is created, edited
//! or fired there, the schedule routes answer `404` and the fire job runs no
//! pass.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_database::DbPool;
use systemprompt_extension::prelude::{ProvideError, Resolved};
use systemprompt_extension::{DynNotificationSink, ResourceVisibility};
use systemprompt_governance::policy::ApprovalRepository;
use systemprompt_traits::core_seam::{
    HeldCallVisibility as HeldCallVisibilityKind, ScheduleVisibility as ScheduleVisibilityKind,
};
use systemprompt_traits::{AgentRegistryProvider, CoreSeam};
use systemprompt_users::UserRepository;

use crate::approvals::{
    ApprovalLinkRepository, ApprovalService, DecisionSealer, HeldCallVisibility,
};
use crate::remote::RemoteRunHandler;
use crate::schedules::{
    ScheduleAgents, ScheduleNotices, ScheduleRepository, ScheduleService, ScheduleVisibility,
    ScheduledSessionNotices,
};
use crate::sessions::{SessionRepository, SessionService};

type HeldCallVisibilitySeam = CoreSeam<dyn ResourceVisibility, HeldCallVisibilityKind>;
type ScheduleVisibilitySeam = CoreSeam<dyn ResourceVisibility, ScheduleVisibilityKind>;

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

pub(crate) fn held_call_visibility(
    r: &Resolved<'_>,
) -> Result<HeldCallVisibilitySeam, ProvideError> {
    let db = r.get::<DbPool>()?;
    let seam: Arc<dyn ResourceVisibility> = Arc::new(HeldCallVisibility::new(
        ApprovalLinkRepository::new(&db),
        SessionRepository::new(&db),
    ));
    Ok(CoreSeam::new(seam))
}

pub(crate) fn schedule_visibility(
    r: &Resolved<'_>,
) -> Result<ScheduleVisibilitySeam, ProvideError> {
    let seam: Arc<dyn ResourceVisibility> = Arc::new(ScheduleVisibility::new(
        ScheduleRepository::new(&r.get::<DbPool>()?),
    ));
    Ok(CoreSeam::new(seam))
}

pub(crate) fn schedule_service(r: &Resolved<'_>) -> Result<ScheduleService, ProvideError> {
    let Some(registry) = r.optional::<Arc<dyn AgentRegistryProvider>>() else {
        return Err(ProvideError::Withheld);
    };
    let db = r.get::<DbPool>()?;
    let mut schedules = ScheduleService::new(
        ScheduleRepository::new(&db),
        r.optional::<RemoteRunHandler>(),
        ScheduleAgents::new(registry, Arc::new(UserRepository::new(&db))),
    );
    if let Some(sink) = r.optional::<DynNotificationSink>() {
        schedules = schedules.notifying(ScheduleNotices::new(sink));
    }
    Ok(schedules)
}

pub(crate) fn scheduled_session_notices(
    r: &Resolved<'_>,
) -> Result<Option<ScheduledSessionNotices>, ProvideError> {
    let db = r.get::<DbPool>()?;
    Ok(r.optional::<DynNotificationSink>().map(|sink| {
        ScheduledSessionNotices::new(ScheduleNotices::new(sink), ScheduleRepository::new(&db))
    }))
}
