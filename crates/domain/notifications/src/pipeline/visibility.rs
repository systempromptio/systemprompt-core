//! The visibility step: may each reader see every resource the event is
//! about, and its excerpt? One `visible_many` call per subject decides all
//! readers still in contention, under the resolver timeout.
//!
//! The first provider naming a subject's kind decides it. A kind no provider
//! names is withheld from every reader ([`Withheld::NoProvider`]): nothing is
//! assumed visible. A provider that times out withholds the subject from
//! every reader it was asked about ([`Withheld::VisibilityTimeout`]). The
//! excerpt is denied by default: it is allowed only when every subject is
//! visible with its excerpt allowed, or, for an event with no subjects, when
//! the reader passed the stream's audience gate. A provider answering fewer
//! verdicts than readers hides the subject from the unanswered readers.
//!
//! [`NotificationPipeline::still_visible`] asks the same providers again when
//! a reader lists their feed, so a row whose subject the reader can no
//! longer see (left the channel, share revoked) is not served. A row with no
//! subjects passed its stream's audience gate at fan-out and stays visible.
//! A provider error or timeout answers [`RowVisibility::Unknown`]: the row
//! is withheld from the page and from every channel, but only a
//! [`RowVisibility::Hidden`] answer (the provider said hidden, or no
//! provider names the kind) closes it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use systemprompt_extension::notifications::{ResourceVisibility, Visibility};
use systemprompt_identifiers::{NotificationId, UserId};
use systemprompt_models::api::KeysetCursor;
use systemprompt_models::notifications::{Notification, SubjectRef};
use systemprompt_traits::RepositoryError;

use super::NotificationPipeline;
use super::withheld::Withheld;
use crate::error::NotificationsResult;
use crate::models::FeedFilter;

pub(crate) const SWEEP_PAGE: u32 = 100;

/// What re-checking one row's subjects for its reader answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowVisibility {
    Visible,
    Hidden,
    Unknown,
}

impl RowVisibility {
    #[must_use]
    pub const fn is_visible(self) -> bool {
        matches!(self, Self::Visible)
    }

    #[must_use]
    pub const fn is_hidden(self) -> bool {
        matches!(self, Self::Hidden)
    }

    const fn of(verdict: Option<&Result<bool, Withheld>>) -> Self {
        match verdict {
            Some(Ok(_)) => Self::Visible,
            Some(Err(Withheld::Hidden { .. } | Withheld::NoProvider { .. })) | None => Self::Hidden,
            Some(Err(_)) => Self::Unknown,
        }
    }
}

pub(crate) fn cursor_of(notification: &Notification) -> Result<KeysetCursor, RepositoryError> {
    notification
        .id
        .to_uuid()
        .map(|id| KeysetCursor::new(notification.created_at, id))
        .map_err(|source| RepositoryError::decode("notifications.id", source))
}

impl NotificationPipeline {
    pub async fn still_visible(
        &self,
        reader: &UserId,
        rows: &[Notification],
    ) -> Vec<RowVisibility> {
        let readers = [(reader.clone(), true)];
        let timeout = self.members().timeout;
        let mut verdicts = Vec::with_capacity(rows.len());
        for row in rows {
            if row.subjects.is_empty() {
                verdicts.push(RowVisibility::Visible);
                continue;
            }
            let verdict =
                check_many(&self.parts.visibilities, &row.subjects, &readers, timeout).await;
            verdicts.push(RowVisibility::of(verdict.first()));
        }
        verdicts
    }

    pub async fn withhold_hidden_unread(&self, user: &UserId, cap: i64) -> NotificationsResult<()> {
        let mut since = None;
        let mut scanned: i64 = 0;
        loop {
            let rows = self
                .parts
                .repos
                .notifications
                .list_feed(
                    user,
                    FeedFilter {
                        since,
                        limit: i64::from(SWEEP_PAGE),
                        attention: None,
                        unread_only: true,
                    },
                )
                .await?;
            let read = rows.len();
            since = rows.last().map(cursor_of).transpose()?;
            let verdicts = self.still_visible(user, &rows).await;
            let hidden: Vec<NotificationId> = rows
                .into_iter()
                .zip(verdicts)
                .filter(|(_, verdict)| verdict.is_hidden())
                .map(|(row, _)| row.id)
                .collect();
            if !hidden.is_empty() {
                self.parts
                    .repos
                    .notifications
                    .mark_read(user, &hidden)
                    .await?;
            }
            scanned += i64::try_from(read).unwrap_or(i64::MAX);
            if u32::try_from(read).is_ok_and(|len| len < SWEEP_PAGE) || scanned >= cap {
                return Ok(());
            }
        }
    }
}

#[must_use]
pub fn has_provider(providers: &[Arc<dyn ResourceVisibility>], kind: &str) -> bool {
    providers.iter().any(|p| p.kinds().contains(&kind))
}

pub(crate) async fn check_many(
    providers: &[Arc<dyn ResourceVisibility>],
    subjects: &[SubjectRef],
    readers: &[(UserId, bool)],
    timeout: Duration,
) -> Vec<Result<bool, Withheld>> {
    if subjects.is_empty() {
        return readers
            .iter()
            .map(|(_, in_audience)| Ok(*in_audience))
            .collect();
    }
    let mut verdicts: Vec<Result<bool, Withheld>> = readers.iter().map(|_| Ok(true)).collect();
    for subject in subjects {
        let kind = subject.kind.as_str();
        let open: Vec<usize> = (0..verdicts.len())
            .filter(|i| verdicts[*i].is_ok())
            .collect();
        if open.is_empty() {
            break;
        }
        let Some(provider) = providers.iter().find(|p| p.kinds().contains(&kind)) else {
            for index in open {
                verdicts[index] = Err(Withheld::NoProvider {
                    kind: kind.to_owned(),
                });
            }
            continue;
        };
        let asked: Vec<UserId> = open.iter().map(|i| readers[*i].0.clone()).collect();
        match tokio::time::timeout(timeout, provider.visible_many(subject, &asked)).await {
            Ok(Ok(answers)) => {
                for (position, index) in open.iter().enumerate() {
                    let verdict = &mut verdicts[*index];
                    match answers.get(position) {
                        Some(Visibility::Visible { excerpt_allowed }) => {
                            if let Ok(allowed) = verdict {
                                *allowed &= *excerpt_allowed;
                            }
                        },
                        Some(Visibility::Hidden) | None => {
                            *verdict = Err(Withheld::Hidden {
                                kind: kind.to_owned(),
                            });
                        },
                    }
                }
            },
            Ok(Err(error)) => {
                let error = Arc::new(error);
                for index in open {
                    verdicts[index] = Err(Withheld::Visibility(Arc::clone(&error)));
                }
            },
            Err(_) => {
                tracing::warn!(
                    kind,
                    readers = open.len(),
                    "Notification visibility check timed out"
                );
                for index in open {
                    verdicts[index] = Err(Withheld::VisibilityTimeout {
                        kind: kind.to_owned(),
                    });
                }
            },
        }
    }
    verdicts
}
