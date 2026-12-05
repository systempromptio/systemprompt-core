use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use chrono::Utc;
use systemprompt_extension::notifications::{ResourceVisibility, Visibility, VisibilityError};
use systemprompt_identifiers::{DocumentId, UserId};
use systemprompt_models::notifications::{Attention, Escalate, FeedQuery, SURFACE_API, SubjectRef};
use systemprompt_notifications::NotificationsError;
use systemprompt_notifications::pipeline::{
    DELIVERY_ABANDONED, MAX_DELIVERY_ATTEMPTS, MAX_VISIBILITY_WAITS, VISIBILITY_UNRESOLVED,
};

use crate::harness::{Harness, delivery_state, mention, profile, share};

#[tokio::test]
async fn a_row_queued_before_a_revocation_is_never_sent_on_any_channel() {
    let h = Harness::new("notif_revoked_queued").await;
    let author = h.user("author", &[]).await;
    let reader = h.user("reader", &[]).await;
    let document = DocumentId::generate();
    let (event, _) = mention(&author, &reader, &document, Utc::now());
    h.emit(&event).await;
    let processed = h.process_pending().await;
    assert_eq!(processed.pending.len(), 1, "the row is queued for delivery");

    h.hidden.hide_document(&document);
    let delivered = h.pipeline.deliver(&processed.pending).await;

    assert_eq!(delivered.delivered, 0);
    assert!(
        h.channel.deliveries().is_empty(),
        "neither the title nor the excerpt reaches a channel"
    );
    let id = &processed.pending[0];
    assert_eq!(
        delivery_state(&h, id).await.0,
        "delivered",
        "the row is closed"
    );
    let row = h.rows_for(&reader).await.remove(0);
    assert!(
        row.read_at.is_some(),
        "the hidden row is withheld from the badge"
    );

    let grace = chrono::Duration::seconds(i64::from(profile().consumer.sweep_secs));
    h.pipeline
        .sweep(Utc::now() + grace + grace)
        .await
        .expect("sweep");
    assert!(
        h.channel.deliveries().is_empty(),
        "a later sweep does not send it either"
    );
    h.finish().await;
}

#[tokio::test]
async fn escalating_a_row_the_reader_can_no_longer_see_is_not_found_and_sends_nothing() {
    let h = Harness::new("notif_revoked_escalate").await;
    let owner = h.user("owner", &[]).await;
    let reader = h.user("reader", &[]).await;
    let document = DocumentId::generate();
    h.emit(&share(&owner, &reader, &document)).await;
    h.drain().await;
    let row = h.rows_for(&reader).await.remove(0);
    assert_eq!(h.channel.deliveries().len(), 1);

    h.hidden.hide_document(&document);
    let refused = h
        .service
        .escalate(&reader, &row.id, Escalate::default(), SURFACE_API)
        .await
        .expect_err("a hidden row is not escalated");

    assert!(
        matches!(refused, NotificationsError::NotFound { .. }),
        "{refused:?}"
    );
    assert_eq!(h.channel.deliveries().len(), 1, "nothing is re-sent");
    assert_eq!(h.rows_for(&reader).await[0].attention, Attention::Agent);
    h.finish().await;
}

#[derive(Default)]
struct Flaky {
    failing: AtomicBool,
}

#[async_trait]
impl ResourceVisibility for Flaky {
    fn kinds(&self) -> &'static [&'static str] {
        &["ledger"]
    }

    async fn visible(
        &self,
        _subject: &SubjectRef,
        _reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        if self.failing.load(Ordering::SeqCst) {
            return Err(VisibilityError::Other {
                kind: "ledger".to_owned(),
                source: Box::new(std::io::Error::other("provider unavailable")),
            });
        }
        Ok(Visibility::Visible {
            excerpt_allowed: true,
        })
    }
}

#[tokio::test]
async fn a_failing_visibility_check_withholds_a_row_without_closing_it() {
    let flaky = Arc::new(Flaky::default());
    let provider = Arc::clone(&flaky);
    let h = Harness::with_seams("notif_visibility_flaky", profile(), move |parts| {
        parts
            .visibilities
            .push(provider as Arc<dyn ResourceVisibility>);
    })
    .await;
    let author = h.user("author", &[]).await;
    let reader = h.user("reader", &[]).await;
    let (mut event, _) = mention(&author, &reader, &DocumentId::generate(), Utc::now());
    event.subjects = vec![SubjectRef::new("ledger", DocumentId::generate().as_str())];
    h.emit(&event).await;
    let processed = h.process_pending().await;
    assert_eq!(processed.pending.len(), 1);

    flaky.failing.store(true, Ordering::SeqCst);
    h.pipeline.deliver(&processed.pending).await;
    let page = h
        .service
        .feed(&reader, FeedQuery::default())
        .await
        .expect("feed");

    assert!(h.channel.deliveries().is_empty(), "nothing is sent");
    assert!(page.notifications.is_empty(), "nothing is served");
    let id = &processed.pending[0];
    assert_eq!(
        delivery_state(&h, id).await.0,
        "pending",
        "the row is left for the sweep"
    );
    assert!(
        h.rows_for(&reader).await[0].read_at.is_none(),
        "a failed check does not close the row"
    );
    assert_eq!(
        h.failures("visibility_unknown").await,
        vec![Some(reader.as_str().to_owned())]
    );

    flaky.failing.store(false, Ordering::SeqCst);
    let grace = chrono::Duration::seconds(i64::from(profile().consumer.sweep_secs));
    h.pipeline
        .sweep(Utc::now() + grace + grace)
        .await
        .expect("sweep");
    assert_eq!(
        h.channel.deliveries().len(),
        1,
        "the row is sent once the provider answers"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_provider_outage_is_not_spent_as_delivery_attempts_and_ends_surfaced() {
    let flaky = Arc::new(Flaky::default());
    let provider = Arc::clone(&flaky);
    let h = Harness::with_seams("notif_visibility_outage", profile(), move |parts| {
        parts
            .visibilities
            .push(provider as Arc<dyn ResourceVisibility>);
    })
    .await;
    let author = h.user("author", &[]).await;
    let reader = h.user("reader", &[]).await;
    let (mut event, _) = mention(&author, &reader, &DocumentId::generate(), Utc::now());
    event.subjects = vec![SubjectRef::new("ledger", DocumentId::generate().as_str())];
    h.emit(&event).await;
    let processed = h.process_pending().await;
    let id = &processed.pending[0];
    flaky.failing.store(true, Ordering::SeqCst);

    for pass in 1..MAX_VISIBILITY_WAITS {
        h.pipeline.deliver(&processed.pending).await;
        assert_eq!(delivery_state(&h, id).await.0, "pending", "pass {pass}");
        if pass == MAX_DELIVERY_ATTEMPTS {
            assert!(
                h.failures(DELIVERY_ABANDONED).await.is_empty(),
                "an outage does not spend the delivery attempts"
            );
        }
    }
    h.pipeline.deliver(&processed.pending).await;

    assert!(
        h.channel.deliveries().is_empty(),
        "nothing is sent unverified"
    );
    assert_eq!(
        delivery_state(&h, id).await.0,
        "delivered",
        "the row is closed at its own limit"
    );
    assert_eq!(
        h.failures(VISIBILITY_UNRESOLVED).await,
        vec![Some(reader.as_str().to_owned())],
        "the closed row is recorded, never silently abandoned"
    );
    assert!(h.failures(DELIVERY_ABANDONED).await.is_empty());
    h.finish().await;
}
