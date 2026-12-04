//! A member's session classifier, contributed through
//! `SessionClassifierSlot`, is built by the kernel under the member's id and
//! run by `session_classifiers`: each verdict lands as `<member>:<slug>`
//! with its score, a session another signal already classified keeps its
//! reason, and an out-of-range score is refused without stopping the run.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_database::DbPool;
use systemprompt_extension::{FactoryError, Resolved};
use systemprompt_identifiers::{Actor, ExtensionId, SessionId, UserId};
use systemprompt_models::analytics::{BehavioralBotReason, BotReasonSlug};
use systemprompt_test_fixtures::{
    ComposedParts, Probe, ensure_test_bootstrap, probe_admitted, resolved_kernel, test_db_pool,
};
use systemprompt_traits::{Dependencies, Job, JobContext};
use systemprompt_users::SessionRepository;
use systemprompt_users::contract::{
    ContributedClassifier, SessionBotVerdict, SessionCandidates, SessionClassifier,
    SessionClassifierError, SessionClassifierSlot, SessionClassifiers,
};
use systemprompt_users::jobs::SessionClassifierJob;
use uuid::Uuid;

use super::session_support::{delete_session, seed_session, unique_session_id};

struct FixedVerdicts {
    verdicts: Vec<SessionBotVerdict>,
}

#[async_trait]
impl SessionClassifier for FixedVerdicts {
    fn name(&self) -> &'static str {
        "fixed"
    }

    async fn classify(
        &self,
        _ctx: &JobContext,
        _candidates: &SessionCandidates,
    ) -> Result<Vec<SessionBotVerdict>, SessionClassifierError> {
        Ok(self.verdicts.clone())
    }
}

fn verdict(session_id: &SessionId, slug: &str, score: i32) -> SessionBotVerdict {
    SessionBotVerdict {
        session_id: session_id.clone(),
        reason: BotReasonSlug::parse(slug).expect("slug"),
        score,
    }
}

async fn stamped(pool: &DbPool, session_id: &SessionId) -> (bool, Option<String>, i32) {
    sqlx::query_as(
        "SELECT is_behavioral_bot, behavioral_bot_reason, behavioral_bot_score \
         FROM user_sessions WHERE session_id = $1",
    )
    .bind(session_id.as_str())
    .fetch_one(&*pool.write_pool())
    .await
    .expect("read stamped row")
}

fn empty_classifier(_: &Resolved<'_>) -> Result<Arc<dyn SessionClassifier>, FactoryError> {
    Ok(Arc::new(FixedVerdicts {
        verdicts: Vec::new(),
    }))
}

fn job_context(pool: DbPool, classifiers: Arc<SessionClassifiers>) -> JobContext {
    let actor = Actor::job(UserId::new("session-classifier-test"), "test".to_owned());
    JobContext::new(actor, Dependencies::new().with(pool).with(classifiers))
}

#[tokio::test]
async fn a_contributed_classifier_is_built_under_its_members_namespace() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let admitted = probe_admitted(ComposedParts {
        probes: vec![Probe::new("site-ops", |c| {
            c.slot::<SessionClassifierSlot>()
                .classifier(empty_classifier);
        })],
        ..ComposedParts::default()
    });
    let kernel = resolved_kernel(&pool, &admitted, Dependencies::new())
        .expect("the kernel builds the classifier slot");
    let classifiers = kernel
        .state()
        .find::<Arc<SessionClassifiers>>()
        .expect("the slot built value is in the state");
    let owners: Vec<_> = classifiers
        .iter()
        .map(|entry| (entry.owner.as_str().to_owned(), entry.classifier.name()))
        .collect();
    assert_eq!(owners, vec![("site-ops".to_owned(), "fixed")]);
}

#[tokio::test]
async fn the_job_stamps_member_verdicts_and_keeps_classified_sessions() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = SessionRepository::new(&pool);
    let fresh = unique_session_id();
    let judged = unique_session_id();
    let refused = unique_session_id();
    for sid in [&fresh, &judged, &refused] {
        seed_session(&repo, sid, &format!("fp-{}", Uuid::new_v4())).await;
    }
    repo.mark_as_behavioral_bot(&judged, BehavioralBotReason::GhostSession)
        .await
        .expect("core reason");

    let classifier: Arc<dyn SessionClassifier> = Arc::new(FixedVerdicts {
        verdicts: vec![
            verdict(&fresh, "template_ua", 40),
            verdict(&judged, "template_ua", 40),
            verdict(&refused, "template_ua", 0),
        ],
    });
    let classifiers = SessionClassifiers::new(vec![ContributedClassifier {
        owner: ExtensionId::try_new("site-ops").expect("member id"),
        classifier,
    }])
    .expect("one classifier");
    let ctx = job_context(Arc::clone(&pool), Arc::new(classifiers));
    let result = SessionClassifierJob.execute(&ctx).await.expect("job runs");

    assert_eq!(result.items_processed, Some(1));
    assert_eq!(result.items_failed, Some(1));
    assert_eq!(
        stamped(&pool, &fresh).await,
        (true, Some("site-ops:template_ua".to_owned()), 40)
    );
    let ghost = BehavioralBotReason::GhostSession;
    assert_eq!(
        stamped(&pool, &judged).await,
        (true, Some(ghost.as_str().to_owned()), ghost.score()),
        "a session another signal classified keeps its reason"
    );
    assert!(
        !stamped(&pool, &refused).await.0,
        "an out-of-range score is refused"
    );

    for sid in [&fresh, &judged, &refused] {
        delete_session(&pool, sid).await;
    }
}

#[test]
fn one_member_naming_two_classifiers_alike_is_refused() {
    let owner = ExtensionId::try_new("site-ops").expect("member id");
    let entry = || ContributedClassifier {
        owner: owner.clone(),
        classifier: Arc::new(FixedVerdicts {
            verdicts: Vec::new(),
        }),
    };
    assert!(SessionClassifiers::new(vec![entry(), entry()]).is_err());
}
