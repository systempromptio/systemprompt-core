//! The job that runs every contributed
//! [`SessionClassifier`](crate::contract::SessionClassifier) and stamps
//! each verdict as the contributing member's namespaced reason.
//!
//! A classifier that fails, or a verdict whose score is out of range, is
//! counted as an error and the rest still run; only sessions no other signal
//! has classified are stamped. With no classifier contributed the run does
//! nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use systemprompt_database::DbPool;
use systemprompt_models::analytics::{MemberBotReason, SessionBotReason};
use systemprompt_provider_contracts::ProviderError;
use systemprompt_traits::{Job, JobContext, JobResult, ProviderResult};
use tracing::{debug, warn};

use crate::SessionRepository;
use crate::contract::{ContributedClassifier, SessionCandidates, SessionClassifiers};

#[derive(Debug, Clone, Copy)]
pub struct SessionClassifierJob;

#[derive(Debug, Default)]
struct Tally {
    marked: u64,
    failed: u64,
}

async fn apply(
    ctx: &JobContext,
    repo: &SessionRepository,
    candidates: &SessionCandidates,
    entry: &ContributedClassifier,
    tally: &mut Tally,
) -> ProviderResult<()> {
    let verdicts = match entry.classifier.classify(ctx, candidates).await {
        Ok(verdicts) => verdicts,
        Err(error) => {
            tally.failed += 1;
            warn!(
                owner = %entry.owner,
                classifier = entry.classifier.name(),
                %error,
                "session classifier failed"
            );
            return Ok(());
        },
    };
    for verdict in verdicts {
        let reason = match MemberBotReason::new(entry.owner.clone(), verdict.reason, verdict.score)
        {
            Ok(reason) => SessionBotReason::Member(reason),
            Err(error) => {
                tally.failed += 1;
                warn!(
                    owner = %entry.owner,
                    classifier = entry.classifier.name(),
                    %error,
                    "session verdict refused"
                );
                continue;
            },
        };
        let marked = repo
            .mark_behavioral_bot(&verdict.session_id, &reason)
            .await
            .map_err(|e| ProviderError::Internal(Box::new(e)))?;
        if marked {
            tally.marked += 1;
        }
    }
    Ok(())
}

#[async_trait]
impl Job for SessionClassifierJob {
    fn name(&self) -> &'static str {
        "session_classifiers"
    }

    fn description(&self) -> &'static str {
        "Runs every member-contributed session classifier and stamps each verdict as the member's namespaced behavioural-bot reason"
    }

    fn schedule(&self) -> &'static str {
        "0 */15 * * * *"
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        let started = Instant::now();
        let Some(classifiers) = ctx.find::<Arc<SessionClassifiers>>().cloned() else {
            debug!("no session classifier is contributed");
            return Ok(JobResult::success().with_stats(0, 0));
        };
        let db = Arc::clone(ctx.get::<DbPool>()?);
        let repo = SessionRepository::new(&db);
        let candidates = SessionCandidates::new(repo.clone());
        let mut tally = Tally::default();
        for entry in classifiers.iter() {
            apply(ctx, &repo, &candidates, entry, &mut tally).await?;
        }
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        debug!(
            marked = tally.marked,
            failed = tally.failed,
            duration_ms,
            "Job completed"
        );
        Ok(JobResult::success()
            .with_stats(tally.marked, tally.failed)
            .with_duration(duration_ms))
    }
}
