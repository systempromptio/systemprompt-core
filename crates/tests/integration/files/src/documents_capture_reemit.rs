//! The operator's capture backfill over real tables: documents written while
//! the brain was unavailable are re-emitted once, scoped to a folder subtree
//! or an owner and bounded by the limit; a dry run writes nothing; a second
//! run after the pipeline has read every event emits nothing; each event
//! carries the landing's payload with the operator in `reemitted_by`; a
//! document in a trashed folder is never re-emitted; and an unavailable sink
//! or an unscoped run is refused.

use systemprompt_extension::BrainSinkError;
use systemprompt_files::documents::DocumentsError;
use systemprompt_files::documents::service::ReemitError;
use systemprompt_identifiers::UserId;

use crate::documents_capture_reemit_fixture::{
    DrainedLedger, document, folder, landed_payloads, report, scope, seeded,
};
use crate::documents_service_fixture::unique;

#[tokio::test]
async fn a_folder_backfill_emits_each_unread_head_once() {
    let s = seeded().await;
    let ledger = DrainedLedger(s.db.clone());
    let operator = UserId::new(unique("reemit-operator"));

    let mut dry = scope(Some(&s.root), None, 100);
    dry.dry_run = true;
    let dry_report = s
        .live
        .service
        .reemit_landed(&dry, &ledger, &operator)
        .await
        .expect("dry run");
    assert_eq!(dry_report, report(2, 0, 0, 2));
    assert!(
        landed_payloads(&s.db, &s.inside[0]).await.is_empty(),
        "a dry run writes nothing"
    );

    let first = s
        .live
        .service
        .reemit_landed(&scope(Some(&s.root), None, 1), &ledger, &operator)
        .await
        .expect("first run");
    assert_eq!(first, report(1, 0, 1, 0));

    let second = s
        .live
        .service
        .reemit_landed(&scope(Some(&s.root), None, 100), &ledger, &operator)
        .await
        .expect("second run");
    assert_eq!(second, report(2, 1, 1, 0));

    let drained = s
        .live
        .service
        .reemit_landed(&scope(Some(&s.root), None, 100), &ledger, &operator)
        .await
        .expect("drained run");
    assert_eq!(drained, report(2, 2, 0, 0));

    for document in &s.inside {
        let payloads = landed_payloads(&s.db, document).await;
        assert_eq!(payloads.len(), 1, "one event per head");
        assert_eq!(payloads[0]["reemitted_by"], operator.as_str());
        assert_eq!(payloads[0]["author"], s.owner.id.as_str());
    }
    assert!(
        landed_payloads(&s.db, &s.outside).await.is_empty(),
        "outside the subtree"
    );
}

#[tokio::test]
async fn an_owner_backfill_reaches_every_folder_of_the_owner() {
    let s = seeded().await;
    let ledger = DrainedLedger(s.db.clone());
    let operator = UserId::new(unique("reemit-operator"));
    let owner_report = s
        .live
        .service
        .reemit_landed(&scope(None, Some(&s.owner.id), 100), &ledger, &operator)
        .await
        .expect("owner run");
    assert_eq!(owner_report, report(3, 0, 3, 0));
}

#[tokio::test]
async fn an_unavailable_sink_or_an_unscoped_run_is_refused() {
    let s = seeded().await;
    let ledger = DrainedLedger(s.db.clone());
    let operator = UserId::new(unique("reemit-operator"));
    let refused = s
        .quiet
        .service
        .reemit_landed(&scope(Some(&s.root), None, 100), &ledger, &operator)
        .await
        .expect_err("no brain");
    assert!(matches!(
        refused,
        ReemitError::Documents(DocumentsError::Brain(BrainSinkError::Unavailable))
    ));
    let unscoped = s
        .live
        .service
        .reemit_landed(&scope(None, None, 100), &ledger, &operator)
        .await
        .expect_err("unscoped");
    assert!(matches!(unscoped, ReemitError::Unscoped));
    assert!(landed_payloads(&s.db, &s.inside[0]).await.is_empty());
}

#[tokio::test]
async fn an_owner_backfill_skips_documents_in_a_trashed_folder() {
    let s = seeded().await;
    let ledger = DrainedLedger(s.db.clone());
    let operator = UserId::new(unique("reemit-operator"));
    let trashed = folder(&s.quiet, &s.owner, None).await;
    let hidden = document(&s.quiet, &s.owner, &trashed).await;
    assert!(
        s.quiet
            .repos
            .folders
            .soft_delete(&trashed)
            .await
            .expect("trash")
    );

    let run = s
        .live
        .service
        .reemit_landed(&scope(None, Some(&s.owner.id), 100), &ledger, &operator)
        .await
        .expect("owner run");
    assert_eq!(
        run,
        report(3, 0, 3, 0),
        "the trashed folder's document is not scanned"
    );
    assert!(landed_payloads(&s.db, &hidden).await.is_empty());
}
