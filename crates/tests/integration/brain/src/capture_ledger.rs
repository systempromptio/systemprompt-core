//! The capture ledger: a drained landed event that a filter gathered counts
//! its revision as read under the pipeline version that read it and under no
//! other; one no filter decided on, or one still waiting in the outbox, does
//! not.

use systemprompt_identifiers::PipelineVersion;

use crate::events::Landed;
use crate::harness::{Harness, Setup};

async fn current(h: &Harness) -> PipelineVersion {
    h.repos
        .pipeline_versions
        .current_version()
        .await
        .expect("version read")
        .expect("a drained round records its pipeline version")
}

#[tokio::test]
async fn a_gathered_landed_revision_reads_as_read() {
    let h = Harness::new("brain_capture_ledger_read").await;
    let author = h.user("author", &[]).await;
    h.model.push(serde_json::json!([]));
    let landed = Landed::new();
    let waiting = Landed::new();

    h.emit(&landed.event(&author)).await;
    h.drain().await;
    h.emit(&waiting.event(&author)).await;

    let version = current(&h).await;
    let read = h
        .repos
        .event_results
        .list_read_revisions(
            &[landed.revision.clone(), waiting.revision.clone()],
            &version,
        )
        .await
        .expect("ledger");
    assert_eq!(read, vec![landed.revision.clone()]);
    let other = h
        .repos
        .event_results
        .list_read_revisions(
            std::slice::from_ref(&landed.revision),
            &PipelineVersion::try_new("0123456789abcdef").expect("version"),
        )
        .await
        .expect("ledger");
    assert!(
        other.is_empty(),
        "a read under another version does not count"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_landed_revision_no_filter_decided_on_is_not_read() {
    let h = Harness::with(
        "brain_capture_ledger_no_filter",
        Setup {
            gather: None,
            ..Setup::default()
        },
    )
    .await;
    let author = h.user("author", &[]).await;
    let landed = Landed::new();

    h.emit(&landed.event(&author)).await;
    h.drain().await;

    let read = h
        .repos
        .event_results
        .list_read_revisions(std::slice::from_ref(&landed.revision), &current(&h).await)
        .await
        .expect("ledger");
    assert!(read.is_empty());
    h.finish().await;
}
