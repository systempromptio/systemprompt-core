use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use systemprompt_extension::notifications::{ResourceVisibility, Visibility, VisibilityError};
use systemprompt_identifiers::{DocumentId, UserId};
use systemprompt_models::notifications::{NotificationEvent, NotificationKind, SubjectRef};

use crate::harness::{Harness, profile};

struct Failing;

#[async_trait]
impl ResourceVisibility for Failing {
    fn kinds(&self) -> &'static [&'static str] {
        &["document"]
    }

    async fn visible(
        &self,
        subject: &SubjectRef,
        _reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        Err(VisibilityError::Other {
            kind: subject.kind.clone(),
            source: Box::new(std::io::Error::other("document store unavailable")),
        })
    }
}

fn opened(actor: &UserId, recipients: &[&UserId], document: &DocumentId) -> NotificationEvent {
    recipients.iter().fold(
        NotificationEvent::new(
            NotificationKind::new(NotificationKind::PROPOSAL_OPENED).expect("kind"),
            actor.clone(),
            Utc::now(),
        )
        .with_subject(SubjectRef::new("document", document.as_str())),
        |event, recipient| event.with_direct_recipient((*recipient).clone(), None),
    )
}

#[tokio::test]
async fn an_opened_proposal_reaches_the_owner_and_an_administrator_who_may_read_it() {
    let h = Harness::new("notif_proposal_opened").await;
    let proposer = h.user("proposer", &[]).await;
    let owner = h.user("owner", &[]).await;
    let admin = h.user("admin", &["admin"]).await;
    let blind_admin = h.user("blind-admin", &["admin"]).await;
    h.hidden.hide_from(&blind_admin);
    let event = opened(
        &proposer,
        &[&owner, &admin, &blind_admin],
        &DocumentId::generate(),
    );

    h.emit(&event).await;
    let drained = h.drain().await;

    assert_eq!(drained.persisted(), 2);
    assert_eq!(h.rows_for(&owner).await.len(), 1);
    assert_eq!(h.rows_for(&admin).await.len(), 1);
    assert!(
        h.rows_for(&blind_admin).await.is_empty(),
        "an administrator the visibility check hides is withheld"
    );
    assert!(h.rows_for(&proposer).await.is_empty());
    h.finish().await;
}

#[tokio::test]
async fn a_failed_visibility_check_withholds_the_opened_proposal_from_everyone() {
    let h = Harness::with_seams("notif_proposal_failed", profile(), |parts| {
        parts
            .visibilities
            .insert(0, Arc::new(Failing) as Arc<dyn ResourceVisibility>);
    })
    .await;
    let proposer = h.user("proposer", &[]).await;
    let owner = h.user("owner", &[]).await;
    let admin = h.user("admin", &["admin"]).await;
    let event = opened(&proposer, &[&owner, &admin], &DocumentId::generate());

    h.emit(&event).await;
    let drained = h.drain().await;

    assert_eq!(drained.persisted(), 0);
    assert!(h.rows_for(&owner).await.is_empty());
    assert!(h.rows_for(&admin).await.is_empty());
    h.finish().await;
}

#[tokio::test]
async fn reprocessing_an_opened_proposal_fact_keeps_one_notice_per_recipient() {
    let h = Harness::new("notif_proposal_retry").await;
    let proposer = h.user("proposer", &[]).await;
    let owner = h.user("owner", &[]).await;
    let admin = h.user("admin", &["admin"]).await;
    let event = opened(&proposer, &[&owner, &admin], &DocumentId::generate());
    h.emit(&event).await;
    let drained = h.drain().await;
    assert_eq!(drained.persisted(), 2);

    h.reprocess(&drained.ids[0], &event).await;

    assert_eq!(h.rows_for(&owner).await.len(), 1);
    assert_eq!(h.rows_for(&admin).await.len(), 1);
    h.finish().await;
}
