//! The feed: pages, capped unread counts, seen and read state, and
//! escalation. A surface records what it showed through
//! [`NotificationsService::seen`].
//!
//! Every row is re-checked against the visibility providers when read, so a
//! reader who lost access to a subject stops seeing its row. A page reads on
//! past hidden rows, at most `SCAN_PAGES` reads, and its cursor is the last
//! row scanned, so keyset paging never revisits or skips a row; a page cut
//! short by that bound still carries a cursor. A hidden unread row is
//! withheld durably by closing it (`read_at`, no receipt, no event), so the
//! capped unread count stays one indexed count of visible rows; computing an
//! unread count first sweeps the unread rows, up to the cap, the same way.
//! A row whose check failed or timed out is left off the page but stays
//! unread. `target` and `escalate` answer `NotFound` for a row the reader
//! can no longer see, so escalation never returns or re-sends it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{NotificationId, UserId};
use systemprompt_models::notifications::{
    Attention, Escalate, FeedQuery, MarkRead, MarkReadOutcome, MarkUnread, MarkUnreadOutcome,
    NOTIFICATION_ESCALATED, NOTIFICATION_READ, NOTIFICATION_UNREAD, Notification,
    NotificationEscalatedPayload, NotificationPage, NotificationReadPayload, NotificationTarget,
    ReceiptState,
};

use systemprompt_traits::EscalationDelivery;

use super::NotificationsService;
use crate::error::{NotificationsError, NotificationsResult};
use crate::models::FeedFilter;
use crate::pipeline::visibility::{RowVisibility, cursor_of};
use crate::repository::UNREAD_CAP;

const MAX_PAGE: u32 = 100;
const SCAN_PAGES: u32 = 4;

impl NotificationsService {
    pub async fn feed(
        &self,
        user: &UserId,
        query: FeedQuery,
    ) -> NotificationsResult<NotificationPage> {
        let limit = query.limit.clamp(1, MAX_PAGE);
        let mut notifications: Vec<Notification> = Vec::new();
        let mut hidden_unread: Vec<NotificationId> = Vec::new();
        let mut since = query.since;
        let mut next_cursor = None;
        for _ in 0..SCAN_PAGES {
            let want = limit.saturating_sub(u32::try_from(notifications.len()).unwrap_or(limit));
            let rows = self
                .repos
                .notifications
                .list_feed(
                    user,
                    FeedFilter {
                        since,
                        limit: i64::from(want),
                        attention: query.attention,
                        unread_only: query.unread_only,
                    },
                )
                .await?;
            let exhausted = u32::try_from(rows.len()).is_ok_and(|len| len < want);
            let last = rows.last().map(cursor_of).transpose()?;
            let verdicts = self.pipeline.still_visible(user, &rows).await;
            for (row, verdict) in rows.into_iter().zip(verdicts) {
                if verdict.is_visible() {
                    notifications.push(row);
                } else if verdict.is_hidden() && row.read_at.is_none() {
                    hidden_unread.push(row.id);
                }
            }
            if exhausted {
                next_cursor = None;
                break;
            }
            since = last;
            next_cursor = last;
            if u32::try_from(notifications.len()).is_ok_and(|len| len >= limit) {
                break;
            }
        }
        if !hidden_unread.is_empty() {
            self.repos
                .notifications
                .mark_read(user, &hidden_unread)
                .await?;
        }
        let (unread, unread_capped) = self.unread_state(user).await?;
        Ok(NotificationPage {
            notifications,
            next_cursor,
            unread,
            unread_capped,
        })
    }

    pub async fn unread_count(&self, user: &UserId) -> NotificationsResult<i64> {
        Ok(self.unread_state(user).await?.0)
    }

    pub async fn unread_state(&self, user: &UserId) -> NotificationsResult<(i64, bool)> {
        self.pipeline
            .withhold_hidden_unread(user, UNREAD_CAP + 1)
            .await?;
        Ok(self.repos.notifications.unread_count(user).await?)
    }

    pub async fn seen(
        &self,
        reader: &UserId,
        ids: &[NotificationId],
        surface: &str,
    ) -> NotificationsResult<usize> {
        Ok(self
            .repos
            .receipts
            .record_owned(reader, ids, surface, ReceiptState::Seen)
            .await?)
    }

    pub async fn mark_read(
        &self,
        user: &UserId,
        request: MarkRead,
        surface: &str,
    ) -> NotificationsResult<MarkReadOutcome> {
        let MarkRead { ids, all } = request;
        let ids = if all {
            self.repos.notifications.mark_all_read(user).await?
        } else {
            self.repos.notifications.mark_read(user, &ids).await?
        };
        self.repos
            .receipts
            .record_detached(&ids, surface, ReceiptState::Read)
            .await?;
        let unread = self.unread_count(user).await?;
        let announced = if all { Vec::new() } else { ids.clone() };
        self.emit(
            user,
            NOTIFICATION_READ,
            &NotificationReadPayload {
                ids: announced,
                unread,
            },
        )
        .await?;
        Ok(MarkReadOutcome { ids, unread })
    }

    pub async fn mark_unread(
        &self,
        user: &UserId,
        request: MarkUnread,
    ) -> NotificationsResult<MarkUnreadOutcome> {
        let ids = self
            .repos
            .notifications
            .mark_unread(user, &request.ids)
            .await?;
        let unread = self.unread_count(user).await?;
        self.emit(
            user,
            NOTIFICATION_UNREAD,
            &NotificationReadPayload {
                ids: ids.clone(),
                unread,
            },
        )
        .await?;
        Ok(MarkUnreadOutcome { ids, unread })
    }

    pub async fn target(
        &self,
        user: &UserId,
        id: &NotificationId,
    ) -> NotificationsResult<NotificationTarget> {
        let notification = self
            .repos
            .notifications
            .find_pooled(user, id)
            .await?
            .ok_or_else(|| NotificationsError::NotFound { id: id.clone() })?;
        self.require_visible(user, &notification).await?;
        NotificationTarget::of(&notification.subjects)
            .ok_or_else(|| NotificationsError::NoTarget { id: id.clone() })
    }

    pub async fn escalate(
        &self,
        user: &UserId,
        id: &NotificationId,
        request: Escalate,
        surface: &str,
    ) -> NotificationsResult<Notification> {
        let Escalate { note } = request;
        let current = self
            .repos
            .notifications
            .find_pooled(user, id)
            .await?
            .ok_or_else(|| NotificationsError::NotFound { id: id.clone() })?;
        self.require_visible(user, &current).await?;
        if current.attention != Attention::Agent {
            return Err(NotificationsError::NotEscalatable {
                id: id.clone(),
                attention: current.attention,
            });
        }
        let escalated = self
            .repos
            .notifications
            .escalate(user, id, note.as_deref())
            .await?
            .ok_or_else(|| NotificationsError::NotEscalatable {
                id: id.clone(),
                attention: current.attention,
            })?;
        self.repos
            .receipts
            .record_detached(std::slice::from_ref(id), surface, ReceiptState::Escalated)
            .await?;
        self.emit(
            user,
            NOTIFICATION_ESCALATED,
            &NotificationEscalatedPayload {
                id: id.clone(),
                attention: escalated.attention,
            },
        )
        .await?;
        if self.escalation == EscalationDelivery::InProcess {
            self.pipeline
                .deliver(std::slice::from_ref(&escalated.id))
                .await;
        }
        Ok(escalated)
    }

    async fn require_visible(
        &self,
        user: &UserId,
        notification: &Notification,
    ) -> NotificationsResult<()> {
        let verdict = self
            .pipeline
            .still_visible(user, std::slice::from_ref(notification))
            .await;
        if verdict
            .first()
            .copied()
            .is_some_and(RowVisibility::is_visible)
        {
            Ok(())
        } else {
            Err(NotificationsError::NotFound {
                id: notification.id.clone(),
            })
        }
    }
}
