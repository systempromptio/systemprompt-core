//! Read, escalation and delivery state of notification rows.
//!
//! A read row that a digest still held is closed as `delivered`: there is
//! nothing left to announce. Escalation returns the row to `pending`, so
//! channels that deliver only `human` attention announce it; surfaces that
//! already hold a `delivered` receipt skip it.
//!
//! A settled subject (a held call that was decided or expired) marks read every
//! unread row of its recipient about it, on the producer's connection, so the
//! rows close in the same transaction as the change that settled the subject.
//!
//! Every transition to `pending` advances `delivery_seq` and restarts
//! `pending_since`. [`NotificationRepository::finish_claim`] closes a row
//! only at the sequence its delivery claim read, so a row re-pended while the
//! pass ran stays `pending` for the pass that announces the change.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{NotificationId, UserId};
use systemprompt_models::notifications::{DeliveryState, Notification, SubjectRef};
use systemprompt_traits::RepositoryError;

use super::NotificationRepository;

impl NotificationRepository {
    pub async fn mark_read(
        &self,
        recipient: &UserId,
        ids: &[NotificationId],
    ) -> Result<Vec<NotificationId>, RepositoryError> {
        Ok(sqlx::query_scalar!(
            r#"UPDATE notifications SET read_at = now(), held_until = NULL,
                   delivery_state = CASE WHEN delivery_state = 'held' THEN 'delivered'
                                         ELSE delivery_state END
               WHERE recipient_user_id = $1 AND id = ANY($2::text[]::uuid[]) AND read_at IS NULL
               RETURNING id::text AS "id!: NotificationId""#,
            recipient as _,
            ids as _,
        )
        .fetch_all(&*self.pools.write)
        .await?)
    }

    pub async fn mark_unread(
        &self,
        recipient: &UserId,
        ids: &[NotificationId],
    ) -> Result<Vec<NotificationId>, RepositoryError> {
        Ok(sqlx::query_scalar!(
            r#"UPDATE notifications SET read_at = NULL
               WHERE recipient_user_id = $1 AND id = ANY($2::text[]::uuid[]) AND read_at IS NOT NULL
               RETURNING id::text AS "id!: NotificationId""#,
            recipient as _,
            ids as _,
        )
        .fetch_all(&*self.pools.write)
        .await?)
    }

    pub async fn mark_all_read(
        &self,
        recipient: &UserId,
    ) -> Result<Vec<NotificationId>, RepositoryError> {
        Ok(sqlx::query_scalar!(
            r#"UPDATE notifications SET read_at = now(), held_until = NULL,
                   delivery_state = CASE WHEN delivery_state = 'held' THEN 'delivered'
                                         ELSE delivery_state END
               WHERE recipient_user_id = $1 AND read_at IS NULL
               RETURNING id::text AS "id!: NotificationId""#,
            recipient as _,
        )
        .fetch_all(&*self.pools.write)
        .await?)
    }

    pub async fn mark_read_by_subject(
        conn: &mut sqlx::PgConnection,
        recipient: &UserId,
        subject: &SubjectRef,
    ) -> Result<u64, RepositoryError> {
        let settled = sqlx::query!(
            r#"UPDATE notifications SET read_at = now(), held_until = NULL,
                   delivery_state = CASE WHEN delivery_state = 'held' THEN 'delivered'
                                         ELSE delivery_state END
               WHERE recipient_user_id = $1 AND read_at IS NULL
                 AND subjects @> jsonb_build_array(jsonb_build_object('kind', $2::text, 'id', $3::text))"#,
            recipient as _,
            subject.kind.as_str(),
            &*subject.id,
        )
        .execute(&mut *conn)
        .await?;
        Ok(settled.rows_affected())
    }

    pub async fn escalate(
        &self,
        recipient: &UserId,
        id: &NotificationId,
        note: Option<&str>,
    ) -> Result<Option<Notification>, RepositoryError> {
        let mut tx = self.pools.write.begin().await?;
        let updated = sqlx::query_scalar!(
            r#"UPDATE notifications
               SET escalated_from = attention, attention = 'human',
                   attention_reason = 'escalated', escalation_note = $3,
                   held_until = NULL, delivery_state = $4,
                   delivery_seq = delivery_seq + 1, pending_since = now()
               WHERE recipient_user_id = $1 AND id = $2::text::uuid AND attention = 'agent'
               RETURNING id::text AS "id!: NotificationId""#,
            recipient as _,
            id as _,
            note,
            DeliveryState::Pending.as_str(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        let notification = match updated {
            Some(id) => Self::find(&mut *tx, recipient, &id).await?,
            None => None,
        };
        tx.commit().await?;
        Ok(notification)
    }
}
