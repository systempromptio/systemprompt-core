//! The capture backfill test rig: two document services over one database,
//! one whose brain sink is unavailable (documents written before capture)
//! and one appending to the outbox, a ledger that counts every emitted
//! landed event as read (a drained pipeline), and a seeded tree: two
//! documents under a root folder subtree and one outside it.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_database::DbPool;
use systemprompt_events::services::durable::{DurableOutbox, ReportingFact, SseEvent};
use systemprompt_extension::brain::{CaptureLedger, CaptureLedgerError};
use systemprompt_extension::{BrainSink, BrainSinkError, DynBrainSink};
use systemprompt_files::DocumentsConfig;
use systemprompt_files::documents::service::{NewFolderRequest, ReemitReport, ReemitScope};
use systemprompt_identifiers::{
    Actor, DocumentFolderId, DocumentId, DocumentRevisionId, EventOutboxId, UserId,
};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::brain::{BRAIN_CONSUMER, BRAIN_EVENT_VERSION, BrainEvent};
use systemprompt_test_fixtures::{test_db_pool, unique_instance};
use systemprompt_traits::RepositoryError;
use tempfile::TempDir;

use crate::documents_service_fixture::{
    GroupSource, Harness, NoBrain, RoleDirectory, allow, create, harness_wired, person, trace,
    unique,
};

struct OutboxSink(DurableOutbox);

#[async_trait]
impl BrainSink for OutboxSink {
    fn is_available(&self) -> bool {
        true
    }

    async fn emit(
        &self,
        conn: &mut sqlx::PgConnection,
        event: &BrainEvent,
    ) -> Result<EventOutboxId, BrainSinkError> {
        let fact = ReportingFact {
            consumer: BRAIN_CONSUMER.to_owned(),
            kind: event.kind.as_str().to_owned(),
            version: BRAIN_EVENT_VERSION,
            data: event,
        };
        self.0
            .append_on(
                conn,
                &Actor::user(event.actor.clone()),
                SseEvent::FactOnly,
                &fact,
            )
            .await
            .map_err(|_| {
                BrainSinkError::Repository(RepositoryError::invalid_argument(
                    "fact",
                    "outbox append failed",
                ))
            })
    }
}

pub(crate) struct DrainedLedger(pub(crate) DbPool);

#[async_trait]
impl CaptureLedger for DrainedLedger {
    async fn read_revisions(
        &self,
        revisions: &[DocumentRevisionId],
    ) -> Result<Vec<DocumentRevisionId>, CaptureLedgerError> {
        let wanted: Vec<String> = revisions.iter().map(ToString::to_string).collect();
        let read: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT fact->'data'->'payload'->>'revision_id' FROM event_outbox
             WHERE consumer = $1 AND fact->>'kind' = 'document.revision.landed'
               AND fact->'data'->'payload'->>'revision_id' = ANY($2)",
        )
        .bind(BRAIN_CONSUMER)
        .bind(&wanted)
        .fetch_all(&*self.0.write_pool())
        .await
        .map_err(RepositoryError::from)?;
        Ok(read.into_iter().map(DocumentRevisionId::new).collect())
    }
}

fn wired(db: DbPool, brain: DynBrainSink) -> Harness {
    harness_wired(
        db,
        (allow(), GroupSource::new(&[]), RoleDirectory::default()),
        Arc::new(TempDir::new().expect("tempdir")),
        DocumentsConfig::default(),
        (None, brain, None),
    )
}

pub(crate) async fn folder(
    h: &Harness,
    owner: &AuthenticatedUser,
    parent: Option<&DocumentFolderId>,
) -> DocumentFolderId {
    h.service
        .create_folder(
            owner,
            NewFolderRequest {
                parent: parent.cloned(),
                name: unique("reemit"),
            },
            &trace(),
        )
        .await
        .expect("folder")
        .id
}

pub(crate) async fn document(
    h: &Harness,
    owner: &AuthenticatedUser,
    folder: &DocumentFolderId,
) -> DocumentId {
    h.service
        .create_from_template(owner, create("blank-text", Some(folder)), &trace())
        .await
        .expect("create")
        .0
        .id
}

pub(crate) fn scope(
    folder: Option<&DocumentFolderId>,
    owner: Option<&UserId>,
    limit: u32,
) -> ReemitScope {
    ReemitScope {
        folder: folder.cloned(),
        owner: owner.cloned(),
        limit,
        dry_run: false,
    }
}

pub(crate) async fn landed_payloads(db: &DbPool, document: &DocumentId) -> Vec<serde_json::Value> {
    sqlx::query_scalar(
        "SELECT fact->'data'->'payload' FROM event_outbox
         WHERE consumer = $1 AND fact->>'kind' = 'document.revision.landed'
           AND fact->'data'->'payload'->>'document_id' = $2",
    )
    .bind(BRAIN_CONSUMER)
    .bind(document.as_str())
    .fetch_all(&*db.write_pool())
    .await
    .expect("payloads")
}

pub(crate) struct Seeded {
    pub(crate) db: DbPool,
    pub(crate) quiet: Harness,
    pub(crate) live: Harness,
    pub(crate) owner: AuthenticatedUser,
    pub(crate) root: DocumentFolderId,
    pub(crate) inside: [DocumentId; 2],
    pub(crate) outside: DocumentId,
}

pub(crate) async fn seeded() -> Seeded {
    let db = test_db_pool().await;
    let quiet = wired(db.clone(), Arc::new(NoBrain));
    let outbox = DurableOutbox::new(db.write_pool().as_ref().clone(), unique_instance());
    let live = wired(db.clone(), Arc::new(OutboxSink(outbox)));
    let owner = person("reemit-owner");
    let root = folder(&quiet, &owner, None).await;
    let child = folder(&quiet, &owner, Some(&root)).await;
    let elsewhere = folder(&quiet, &owner, None).await;
    let inside = [
        document(&quiet, &owner, &root).await,
        document(&quiet, &owner, &child).await,
    ];
    let outside = document(&quiet, &owner, &elsewhere).await;
    Seeded {
        db,
        quiet,
        live,
        owner,
        root,
        inside,
        outside,
    }
}

pub(crate) const fn report(
    scanned: u64,
    skipped: u64,
    emitted: u64,
    would_emit: u64,
) -> ReemitReport {
    ReemitReport {
        scanned,
        skipped,
        emitted,
        would_emit,
    }
}
