//! An opened proposal records one `document.proposal.opened` fact addressed to
//! the document's owner and the administrators, never the proposer, and the
//! document visibility the notifications pipeline applies delivers it only to
//! a recipient who may read the proposal.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use sqlx::PgConnection;

use systemprompt_extension::{
    DynBrainSink, DynNotificationSink, NotificationSink, NotificationSinkError, ResourceVisibility,
    Visibility,
};
use systemprompt_files::DocumentsConfig;
use systemprompt_files::documents::DocumentVisibility;
use systemprompt_identifiers::{DocumentId, DocumentProposalId, UserId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{AccessLevel, ProposalStatus};
use systemprompt_models::notifications::{
    NOTIFICATIONS_CONSUMER, NotificationEvent, NotificationKind, SubjectRef,
};
use systemprompt_test_fixtures::{fixture_notification_sink, test_db_pool};
use tempfile::TempDir;

use crate::documents_proposals::{grant, memo, outline, propose_as, rewrite};
use crate::documents_service_fixture::{
    GroupSource, Harness, NoBrain, RoleDirectory, allow, api_author, harness_configured,
    harness_wired, person, trace,
};

struct Cast {
    owner: AuthenticatedUser,
    proposer: AuthenticatedUser,
    stranger: AuthenticatedUser,
    admin_granted: AuthenticatedUser,
    admin_ungranted: AuthenticatedUser,
}

impl Cast {
    fn new() -> Self {
        Self {
            owner: person("notice-owner"),
            proposer: person("notice-proposer"),
            stranger: person("notice-stranger"),
            admin_granted: person("notice-admin-granted"),
            admin_ungranted: person("notice-admin-ungranted"),
        }
    }

    fn directory(&self) -> RoleDirectory {
        RoleDirectory::default()
            .with_role("admin", &[&self.admin_granted.id, &self.admin_ungranted.id])
    }
}

async fn harness_for(directory: RoleDirectory) -> Harness {
    harness_configured(
        allow(),
        GroupSource::new(&[]),
        Arc::new(TempDir::new().expect("tempdir")),
        directory,
        DocumentsConfig::default(),
    )
    .await
}

async fn opened_facts(proposal: &DocumentProposalId) -> Vec<NotificationEvent> {
    let db = test_db_pool().await;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT fact->'data' FROM event_outbox \
         WHERE consumer = $1 AND channel = 'fact' \
         AND fact->'data'->>'kind' = $2 \
         AND fact->'data'->'payload'->>'proposal_id' = $3",
    )
    .bind(NOTIFICATIONS_CONSUMER)
    .bind(NotificationKind::PROPOSAL_OPENED)
    .bind(proposal.as_str())
    .fetch_all(db.write_pool().as_ref())
    .await
    .expect("outbox facts");
    rows.into_iter()
        .map(|row| serde_json::from_value(row).expect("the fact decodes as an event"))
        .collect()
}

async fn revision_count(document: &DocumentId) -> i64 {
    let db = test_db_pool().await;
    sqlx::query_scalar("SELECT COUNT(*) FROM document_revisions WHERE document_id = $1::uuid")
        .bind(document.as_str())
        .fetch_one(db.write_pool().as_ref())
        .await
        .expect("revision count")
}

fn addressed(event: &NotificationEvent) -> Vec<UserId> {
    event
        .direct_recipients
        .iter()
        .map(|recipient| recipient.user.clone())
        .collect()
}

async fn open_proposal(
    h: &Harness,
    cast: &Cast,
    proposer: &AuthenticatedUser,
) -> DocumentProposalId {
    let (document, _) = memo(h, &cast.owner, None).await;
    if proposer.id != cast.owner.id {
        grant(h, &cast.owner, &document, proposer, AccessLevel::Comment).await;
    }
    grant(
        h,
        &cast.owner,
        &document,
        &cast.admin_granted,
        AccessLevel::View,
    )
    .await;
    let projection = outline(h, &cast.owner, &document, None).await;
    let proposed = propose_as(
        h,
        proposer,
        &document,
        vec![rewrite(&projection, "beta", "BETA")],
        api_author(),
    )
    .await
    .expect("propose");
    assert_eq!(proposed.proposal.status, ProposalStatus::Open);
    proposed.proposal.id
}

#[tokio::test]
async fn an_opened_proposal_addresses_the_owner_and_administrators_and_not_the_proposer() {
    let cast = Cast::new();
    let h = harness_for(cast.directory()).await;
    let proposal = open_proposal(&h, &cast, &cast.proposer).await;

    let facts = opened_facts(&proposal).await;
    assert_eq!(facts.len(), 1, "one fact per opened proposal");
    let to = addressed(&facts[0]);
    assert!(to.contains(&cast.owner.id), "the owner is addressed");
    assert!(
        to.contains(&cast.admin_granted.id),
        "an administrator is addressed"
    );
    assert!(
        to.contains(&cast.admin_ungranted.id),
        "an administrator is addressed"
    );
    assert!(
        !to.contains(&cast.proposer.id),
        "the proposer is not told of their own act"
    );
    assert!(
        !to.contains(&cast.stranger.id),
        "a non-owner non-admin is not addressed"
    );
    assert_eq!(to.len(), 3);
    assert_eq!(facts[0].actor, cast.proposer.id);
}

#[tokio::test]
async fn only_recipients_who_may_read_the_proposal_see_its_notice() {
    let cast = Cast::new();
    let h = harness_for(cast.directory()).await;
    let proposal = open_proposal(&h, &cast, &cast.proposer).await;
    let facts = opened_facts(&proposal).await;
    let subject = facts[0]
        .subjects
        .first()
        .expect("the notice names its document");
    assert_eq!(subject.kind, "document");

    let visibility = DocumentVisibility::new(Arc::clone(&h.access), Arc::clone(&h.repos));
    let readers = [
        cast.owner.id.clone(),
        cast.admin_granted.id.clone(),
        cast.admin_ungranted.id.clone(),
        cast.stranger.id.clone(),
    ];
    let verdicts = visibility
        .visible_many(subject, &readers)
        .await
        .expect("visibility");

    assert!(
        matches!(verdicts[0], Visibility::Visible { .. }),
        "the owner sees it"
    );
    assert!(
        matches!(verdicts[1], Visibility::Visible { .. }),
        "an administrator holding a level on the document sees it"
    );
    assert_eq!(
        verdicts[2],
        Visibility::Hidden,
        "an administrator who cannot read the document is withheld"
    );
    assert_eq!(verdicts[3], Visibility::Hidden);
    for reader in [&cast.owner, &cast.admin_granted] {
        h.service
            .proposal(reader, &proposal, &trace())
            .await
            .expect("a recipient who sees the notice can open the proposal");
    }
    assert!(
        h.service
            .proposal(&cast.admin_ungranted, &proposal, &trace())
            .await
            .is_err(),
        "the withheld administrator cannot open the proposal either"
    );
}

#[tokio::test]
async fn the_owner_proposing_on_their_own_document_notifies_only_the_administrators() {
    let cast = Cast::new();
    let h = harness_for(cast.directory()).await;
    let proposal = open_proposal(&h, &cast, &cast.owner).await;

    let facts = opened_facts(&proposal).await;
    assert_eq!(facts.len(), 1);
    let to = addressed(&facts[0]);
    assert!(!to.contains(&cast.owner.id));
    assert_eq!(to.len(), 2);
}

#[tokio::test]
async fn a_directory_failure_stores_no_revision_proposal_or_notice() {
    let cast = Cast::new();
    let h = harness_for(cast.directory().failing_members()).await;
    let (document, _) = memo(&h, &cast.owner, None).await;
    grant(
        &h,
        &cast.owner,
        &document,
        &cast.proposer,
        AccessLevel::Comment,
    )
    .await;
    let projection = outline(&h, &cast.owner, &document, None).await;
    let revisions_before = revision_count(&document).await;

    let refused = propose_as(
        &h,
        &cast.proposer,
        &document,
        vec![rewrite(&projection, "beta", "BETA")],
        api_author(),
    )
    .await;

    assert!(refused.is_err(), "the administrators could not be resolved");
    let open = h
        .service
        .list_proposals(&cast.owner, &document, Some(ProposalStatus::Open), &trace())
        .await
        .expect("list");
    assert!(open.is_empty(), "no proposal is stored without its notice");
    assert_eq!(
        revision_count(&document).await,
        revisions_before,
        "the proposed revision is not written when the recipients cannot be resolved"
    );
}

struct Switchable {
    inner: DynNotificationSink,
    failing: AtomicBool,
}

#[async_trait]
impl NotificationSink for Switchable {
    fn is_available(&self) -> bool {
        true
    }

    async fn emit(
        &self,
        conn: &mut PgConnection,
        event: &NotificationEvent,
    ) -> Result<(), NotificationSinkError> {
        if self.failing.load(Ordering::SeqCst) {
            return Err(sqlx::Error::PoolClosed.into());
        }
        self.inner.emit(conn, event).await
    }

    async fn settle_subject(
        &self,
        conn: &mut PgConnection,
        recipient: &UserId,
        subject: &SubjectRef,
    ) -> Result<u64, NotificationSinkError> {
        self.inner.settle_subject(conn, recipient, subject).await
    }
}

#[tokio::test]
async fn a_failed_notice_leaves_the_proposers_previous_proposal_open() {
    let cast = Cast::new();
    let db = test_db_pool().await;
    let sink = Arc::new(Switchable {
        inner: fixture_notification_sink(&db),
        failing: AtomicBool::new(false),
    });
    let brain: DynBrainSink = Arc::new(NoBrain);
    let h = harness_wired(
        db,
        (allow(), GroupSource::new(&[]), cast.directory()),
        Arc::new(TempDir::new().expect("tempdir")),
        DocumentsConfig::default(),
        (None, brain, Some(Arc::clone(&sink) as DynNotificationSink)),
    );
    let first = open_proposal(&h, &cast, &cast.proposer).await;
    let document = h
        .service
        .proposal(&cast.owner, &first, &trace())
        .await
        .expect("first proposal")
        .document_id;
    let projection = outline(&h, &cast.owner, &document, None).await;

    sink.failing.store(true, Ordering::SeqCst);
    let refused = propose_as(
        &h,
        &cast.proposer,
        &document,
        vec![rewrite(&projection, "gamma", "GAMMA")],
        api_author(),
    )
    .await;

    assert!(refused.is_err(), "the notice could not be recorded");
    let open = h
        .service
        .list_proposals(&cast.owner, &document, Some(ProposalStatus::Open), &trace())
        .await
        .expect("list");
    assert_eq!(
        open.iter().map(|p| p.id.clone()).collect::<Vec<_>>(),
        vec![first],
        "the earlier proposal is not superseded by one that never committed"
    );
}
