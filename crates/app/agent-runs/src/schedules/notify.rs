//! Telling a schedule's owner that a fire started nothing.
//!
//! [`ScheduleNotices`] emits `session.schedule_failed` to the owner for
//! every fire that started nothing, and `session.schedule_paused` instead when
//! that fire paused the schedule with `RepeatedFailure`, or with
//! `AgentNotPermitted` because its owner may no longer run its agent. Each
//! event is about the schedule ([`SCHEDULE_SUBJECT`]), and
//! [`ScheduleVisibility`] shows a schedule to its owner only, so the
//! notifications pipeline delivers it rather than withholding a subject kind no
//! provider names. A sink that is absent or unavailable skips the notice; a
//! notice that cannot be written is logged and never fails the fire pass.
//! [`ScheduledSessionNotices`] tells the owner through the same path when a
//! session a fire started fails, and `session.schedule_finished` when it
//! finishes. The finished notice is inbox-only: the push channel delivers
//! `Attention::Human` alone, no kind declares a default of its own, so the
//! notice is emitted at `Attention::Agent`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_extension::DynNotificationSink;
use systemprompt_extension::notifications::{ResourceVisibility, Visibility, VisibilityError};
use systemprompt_identifiers::{ScheduledJobId, UserId};
use systemprompt_models::notifications::{
    Attention, NotificationEvent, NotificationKind, SCHEDULE_SUBJECT, SubjectRef,
};

use super::repository::ScheduleRepository;
use super::rows::ScheduleRow;

pub const SCHEDULE_FAILED_KIND: &str = "session.schedule_failed";
pub const SCHEDULE_PAUSED_KIND: &str = "session.schedule_paused";
pub const SCHEDULE_FINISHED_KIND: &str = "session.schedule_finished";

/// What one failed fire tells the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailedFire {
    Failed { failures: i32 },
    Paused { failures: i32 },
    NotPermitted,
    SessionFailed,
}

/// A failed fire as the owner is told of it: the kind, the cause, and when.
#[derive(Debug, Clone, Copy)]
pub struct FailureNotice<'a> {
    pub fire: FailedFire,
    pub reason: &'a str,
    pub at: DateTime<Utc>,
}

#[must_use]
pub fn failure_event(
    row: &ScheduleRow,
    fire: FailedFire,
    reason: &str,
    at: DateTime<Utc>,
) -> Option<NotificationEvent> {
    let (kind, title, body) = match fire {
        FailedFire::Failed { failures } => (
            SCHEDULE_FAILED_KIND,
            format!("Schedule \"{}\" did not run", row.name),
            format!("Its fire started nothing ({failures} in a row): {reason}"),
        ),
        FailedFire::Paused { failures } => (
            SCHEDULE_PAUSED_KIND,
            format!("Schedule \"{}\" is paused", row.name),
            format!(
                "It was paused after {failures} fires in a row started nothing; resume it once the cause is fixed. Last: {reason}"
            ),
        ),
        FailedFire::NotPermitted => (
            SCHEDULE_PAUSED_KIND,
            format!("Schedule \"{}\" is paused", row.name),
            format!(
                "It was paused because its owner may no longer run agent {}; resume it once access is restored. {reason}",
                row.agent_name
            ),
        ),
        FailedFire::SessionFailed => (
            SCHEDULE_FAILED_KIND,
            format!("Schedule \"{}\" did not finish", row.name),
            format!("The session its fire started failed: {reason}"),
        ),
    };
    let kind = match NotificationKind::new(kind) {
        Ok(kind) => kind,
        Err(error) => {
            tracing::warn!(schedule = %row.id, %error, "a schedule notice kind is invalid");
            return None;
        },
    };
    Some(
        NotificationEvent::new(kind, row.user_id.clone(), at)
            .with_actor_is_system(true)
            .with_via_agent(row.agent_name.clone())
            .with_subject(SubjectRef::new(SCHEDULE_SUBJECT, row.id.as_str()))
            .with_direct_recipient(row.user_id.clone(), Some(Attention::Human))
            .with_sender_attention(Attention::Human)
            .with_title(title)
            .with_body(body),
    )
}

#[must_use]
pub fn finished_event(row: &ScheduleRow, at: DateTime<Utc>) -> Option<NotificationEvent> {
    let kind = match NotificationKind::new(SCHEDULE_FINISHED_KIND) {
        Ok(kind) => kind,
        Err(error) => {
            tracing::warn!(schedule = %row.id, %error, "a schedule notice kind is invalid");
            return None;
        },
    };
    Some(
        NotificationEvent::new(kind, row.user_id.clone(), at)
            .with_actor_is_system(true)
            .with_via_agent(row.agent_name.clone())
            .with_subject(SubjectRef::new(SCHEDULE_SUBJECT, row.id.as_str()))
            .with_direct_recipient(row.user_id.clone(), Some(Attention::Agent))
            .with_sender_attention(Attention::Agent)
            .with_title(format!("Schedule \"{}\" finished", row.name))
            .with_body("The session its fire started finished."),
    )
}

#[derive(Clone)]
pub struct ScheduleNotices {
    sink: DynNotificationSink,
}

impl std::fmt::Debug for ScheduleNotices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScheduleNotices")
            .field("available", &self.sink.is_available())
            .finish()
    }
}

impl ScheduleNotices {
    #[must_use]
    pub const fn new(sink: DynNotificationSink) -> Self {
        Self { sink }
    }

    pub async fn failed(
        &self,
        repo: &ScheduleRepository,
        row: &ScheduleRow,
        notice: FailureNotice<'_>,
    ) {
        if !self.sink.is_available() {
            tracing::debug!(schedule = %row.id, "notifications unavailable; failed fire not notified");
            return;
        }
        let Some(event) = failure_event(row, notice.fire, notice.reason, notice.at) else {
            return;
        };
        let mut conn = match repo.connection().await {
            Ok(conn) => conn,
            Err(error) => {
                tracing::warn!(schedule = %row.id, %error, "a failed fire's notice found no connection");
                return;
            },
        };
        if let Err(error) = self.sink.emit(&mut conn, &event).await {
            tracing::warn!(schedule = %row.id, %error, "a failed fire's notice was not written");
        }
    }

    pub async fn finished(&self, repo: &ScheduleRepository, row: &ScheduleRow, at: DateTime<Utc>) {
        if !self.sink.is_available() {
            tracing::debug!(schedule = %row.id, "notifications unavailable; finished run not notified");
            return;
        }
        let Some(event) = finished_event(row, at) else {
            return;
        };
        let mut conn = match repo.connection().await {
            Ok(conn) => conn,
            Err(error) => {
                tracing::warn!(schedule = %row.id, %error, "a finished run's notice found no connection");
                return;
            },
        };
        if let Err(error) = self.sink.emit(&mut conn, &event).await {
            tracing::warn!(schedule = %row.id, %error, "a finished run's notice was not written");
        }
    }
}

/// Tells a schedule's owner that a session one of its fires started failed.
#[derive(Debug, Clone)]
pub struct ScheduledSessionNotices {
    notices: ScheduleNotices,
    repo: ScheduleRepository,
}

impl ScheduledSessionNotices {
    #[must_use]
    pub const fn new(notices: ScheduleNotices, repo: ScheduleRepository) -> Self {
        Self { notices, repo }
    }

    pub async fn session_failed(&self, schedule: &ScheduledJobId, owner: &UserId, reason: &str) {
        let row = match self.repo.find_owned_schedule(schedule, owner).await {
            Ok(Some(row)) => row,
            Ok(None) => {
                tracing::debug!(%schedule, "a failed scheduled session's schedule is gone; no notice");
                return;
            },
            Err(error) => {
                tracing::warn!(%schedule, %error, "a failed scheduled session's schedule could not be read");
                return;
            },
        };
        self.notices
            .failed(
                &self.repo,
                &row,
                FailureNotice {
                    fire: FailedFire::SessionFailed,
                    reason,
                    at: Utc::now(),
                },
            )
            .await;
    }

    pub async fn session_finished(&self, schedule: &ScheduledJobId, owner: &UserId) {
        let row = match self.repo.find_owned_schedule(schedule, owner).await {
            Ok(Some(row)) => row,
            Ok(None) => {
                tracing::debug!(%schedule, "a finished scheduled session's schedule is gone; no notice");
                return;
            },
            Err(error) => {
                tracing::warn!(%schedule, %error, "a finished scheduled session's schedule could not be read");
                return;
            },
        };
        self.notices.finished(&self.repo, &row, Utc::now()).await;
    }
}

/// Shows a schedule to its owner only.
#[derive(Debug, Clone)]
pub struct ScheduleVisibility {
    repo: ScheduleRepository,
}

impl ScheduleVisibility {
    #[must_use]
    pub const fn new(repo: ScheduleRepository) -> Self {
        Self { repo }
    }
}

impl ScheduleVisibility {
    pub const KINDS: &'static [&'static str] = &[SCHEDULE_SUBJECT];
}

#[async_trait::async_trait]
impl ResourceVisibility for ScheduleVisibility {
    fn kinds(&self) -> &'static [&'static str] {
        Self::KINDS
    }

    async fn visible(
        &self,
        subject: &SubjectRef,
        reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        let Ok(id) = ScheduledJobId::try_new(subject.id.as_str()) else {
            return Ok(Visibility::Hidden);
        };
        match self.repo.find_owned_schedule(&id, reader).await {
            Ok(Some(_)) => Ok(Visibility::Visible {
                excerpt_allowed: true,
            }),
            Ok(None) => Ok(Visibility::Hidden),
            Err(error) => Err(VisibilityError::Other {
                kind: SCHEDULE_SUBJECT.to_owned(),
                source: Box::new(error),
            }),
        }
    }
}
