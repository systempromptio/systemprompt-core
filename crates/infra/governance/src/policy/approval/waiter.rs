//! Blocking on a held call until a human answers it.
//!
//! The wait is a poll rather than a `LISTEN`/`NOTIFY` or an in-process
//! `Notify`: the process that parks the call and the one that records its
//! decision are separate, so no in-process primitive can carry the wake-up,
//! and a dedicated listener connection per held call costs more than a query
//! every [`POLL_INTERVAL`]. The bound on total polling is the caller's hold,
//! not the approval's lifetime: an unanswered call is handed back as pending
//! and re-enters the wait on retry.
//!
//! The wait is the caller's own: a row another user's call opened reads as
//! [`ApprovalOutcome::Missing`]. An allow reads as `Approved` only when the
//! approval decider recorded it (`decision_marker`), its approver is its
//! requester and its window has not ended; any other allow reads as
//! `Denied`, or `Expired` once its window has ended. The waiter decides
//! nothing: the spend verifies the seal and repeats every condition.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use super::repository::{ApprovalRepository, ApprovalRequest, ApprovalStatus};
use systemprompt_identifiers::{CallId, UserId};

const POLL_INTERVAL: Duration = Duration::from_millis(500);

/// How a wait ended.
#[derive(Debug, Clone)]
pub enum ApprovalOutcome {
    Approved(Box<ApprovalRequest>),
    Denied(Box<ApprovalRequest>),
    Expired(Box<ApprovalRequest>),
    StillPending(Box<ApprovalRequest>),
    Missing,
}

enum Read {
    Settled(ApprovalOutcome),
    Waiting(ApprovalRequest),
    Unread,
}

async fn allow_of(repo: &ApprovalRepository, request: ApprovalRequest) -> ApprovalOutcome {
    match repo.find_decision(&request.call_id).await {
        Ok(Some(decision)) if decision.by_decider() && decision.by_requester() => {
            if decision.admits_at(chrono::Utc::now()) {
                ApprovalOutcome::Approved(Box::new(request))
            } else {
                ApprovalOutcome::Expired(Box::new(request))
            }
        },
        Ok(_) => {
            tracing::warn!(
                call_id = %request.call_id,
                "an allow not recorded by the approval decider for its requester; \
                 treating the call as denied"
            );
            ApprovalOutcome::Denied(Box::new(request))
        },
        Err(err) => {
            tracing::warn!(
                call_id = %request.call_id,
                error = %err,
                "could not read the allow's decision; treating the call as denied"
            );
            ApprovalOutcome::Denied(Box::new(request))
        },
    }
}

async fn read(repo: &ApprovalRepository, call_id: &CallId, caller: &UserId) -> Read {
    match repo.find(call_id).await {
        Ok(Some(request)) if request.requested_by != *caller => {
            Read::Settled(ApprovalOutcome::Missing)
        },
        Ok(Some(request)) => match request.status {
            ApprovalStatus::Approved | ApprovalStatus::AllowedForSession => {
                Read::Settled(allow_of(repo, request).await)
            },
            ApprovalStatus::Denied => Read::Settled(ApprovalOutcome::Denied(Box::new(request))),
            ApprovalStatus::Expired => Read::Settled(ApprovalOutcome::Expired(Box::new(request))),
            ApprovalStatus::Pending if request.expires_at <= chrono::Utc::now() => {
                Read::Settled(ApprovalOutcome::Expired(Box::new(request)))
            },
            ApprovalStatus::Pending => Read::Waiting(request),
        },
        Ok(None) => {
            tracing::error!(
                call_id = %call_id,
                "approval row vanished while a call was waiting on it; \
                 treating the call as denied"
            );
            Read::Settled(ApprovalOutcome::Missing)
        },
        Err(err) => {
            tracing::warn!(
                call_id = %call_id,
                error = %err,
                "could not read the approval row; retrying within the hold budget"
            );
            Read::Unread
        },
    }
}

pub async fn wait_for_decision(
    repo: &ApprovalRepository,
    call_id: &CallId,
    hold: Duration,
    caller: &UserId,
) -> ApprovalOutcome {
    let deadline = tokio::time::Instant::now() + hold;
    let mut last_seen: Option<ApprovalRequest> = None;

    loop {
        match read(repo, call_id, caller).await {
            Read::Settled(ApprovalOutcome::Missing) => {
                return last_seen.map_or(ApprovalOutcome::Missing, |r| {
                    ApprovalOutcome::Denied(Box::new(r))
                });
            },
            Read::Settled(outcome) => return outcome,
            Read::Waiting(request) => last_seen = Some(request),
            Read::Unread => {},
        }

        let now = tokio::time::Instant::now();
        if now >= deadline {
            return last_seen.map_or(ApprovalOutcome::Missing, |r| {
                ApprovalOutcome::StillPending(Box::new(r))
            });
        }
        tokio::time::sleep(POLL_INTERVAL.min(deadline - now)).await;
    }
}
