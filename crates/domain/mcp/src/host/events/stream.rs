//! One open `events/stream`: where it starts, what it replays, and the loop
//! that delivers until the subscriber leaves, access is lost or the maximum
//! lifetime passes.
//!
//! A cursor is the `seq` of the last row a subscriber was sent or passed. With
//! no cursor the stream starts at the server's newest row. A cursor the log
//! cannot honour (unreadable, ahead of the log, or behind what retention or
//! `maxAgeMs` still serves) moves the start forward and reports
//! `truncated: true`; it is never an error.
//!
//! The loop reads on every publish wake and on every heartbeat. The heartbeat
//! also re-authorises the subscriber and re-attests its account and session;
//! a refusal of either ends the stream with `notifications/events/terminated`.
//! Every other ending is the closing result, after which the subscriber
//! reconnects from its cursor: the maximum lifetime, the expiry of the
//! credential that opened the stream when that comes first, and an
//! attestation that could not be read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use chrono::Utc;
use rmcp::model::{CustomResult, ServerNotification};
use rmcp::service::{RequestContext, RoleServer};
use systemprompt_identifiers::UserId;
use systemprompt_models::RequestContext as SysRequestContext;
use systemprompt_models::mcp::EventSubscription;

use super::super::server::ToolsetServer;
use super::McpEventHub;
use super::wire::{self, StreamParams};
use crate::repository::EventRead;

const PAGE: i64 = 200;

pub(super) struct OpenStream<'a> {
    pub server: &'a ToolsetServer,
    pub hub: &'a McpEventHub,
    pub toolset: usize,
    pub params: &'a StreamParams,
    pub context: &'a SysRequestContext,
}

struct Start {
    cursor: i64,
    truncated: bool,
}

enum Step {
    Continue,
    Closed,
}

impl OpenStream<'_> {
    pub(super) async fn run(&self, ctx: &RequestContext<RoleServer>) -> CustomResult {
        let subscription = &ctx.id;
        let heartbeat = self.hub.config.grant_heartbeat(self.params.heartbeat_ms);
        let start = self.start().await;
        let mut position = start.cursor;
        let opened = wire::active(
            position,
            start.truncated,
            u64::try_from(heartbeat.as_millis()).unwrap_or(u64::MAX),
            subscription,
        );
        if !send(ctx, opened).await {
            return wire::closed(subscription);
        }

        let mut wake = self.hub.wake.clone();
        let mut woken = true;
        let mut ticker =
            tokio::time::interval_at(tokio::time::Instant::now() + heartbeat, heartbeat);
        let lifetime = tokio::time::sleep(self.lifetime());
        tokio::pin!(lifetime);

        loop {
            if matches!(self.deliver(ctx, &mut position).await, Step::Closed) {
                break;
            }
            tokio::select! {
                () = ctx.ct.cancelled() => break,
                () = &mut lifetime => break,
                changed = wake.changed(), if woken => woken = changed.is_ok(),
                _ = ticker.tick() => {
                    if !self.server.event_permitted(self.toolset, self.context).await {
                        tracing::warn!(event = %self.params.name, "event stream ended: access revoked");
                        send(ctx, wire::terminated_forbidden(subscription)).await;
                        break;
                    }
                    match self.server.caller_live(self.context).await {
                        Ok(true) => {},
                        Ok(false) => {
                            tracing::warn!(event = %self.params.name, "event stream ended: credential no longer valid");
                            send(ctx, wire::terminated_unauthenticated(subscription)).await;
                            break;
                        },
                        Err(error) => {
                            tracing::warn!(event = %self.params.name, error = %error, "event stream closed: the caller could not be re-attested");
                            break;
                        },
                    }
                    if !send(ctx, wire::heartbeat(position, subscription)).await {
                        break;
                    }
                },
            }
        }
        wire::closed(subscription)
    }

    async fn deliver(&self, ctx: &RequestContext<RoleServer>, position: &mut i64) -> Step {
        let subscription = self.subscription();
        let toolset = &self.server.inner.toolsets[self.toolset];
        loop {
            let page = self
                .hub
                .repository
                .list_after(EventRead {
                    server: &self.server.inner.server_id,
                    name: &self.params.name,
                    user: self.user_id(),
                    after: *position,
                    limit: PAGE,
                })
                .await;
            let rows = match page {
                Ok(rows) => rows,
                Err(error) => {
                    tracing::warn!(event = %self.params.name, error = %error, "event log read failed; the stream retries");
                    return if send(ctx, wire::transient_error(&ctx.id)).await {
                        Step::Continue
                    } else {
                        Step::Closed
                    };
                },
            };
            let full = rows.len() >= usize::try_from(PAGE).unwrap_or(usize::MAX);
            for row in &rows {
                if toolset.accepts(&subscription, row)
                    && !send(ctx, wire::event(row, &ctx.id)).await
                {
                    return Step::Closed;
                }
                *position = row.cursor;
            }
            if !full {
                return Step::Continue;
            }
        }
    }

    async fn start(&self) -> Start {
        let server = &self.server.inner.server_id;
        let repository = &self.hub.repository;
        let head = match repository.head(server).await {
            Ok(head) => head,
            Err(error) => {
                tracing::warn!(error = %error, "event log head unreadable; the stream starts at zero");
                return Start {
                    cursor: 0,
                    truncated: self.params.cursor.is_some(),
                };
            },
        };
        let Some(requested) = self.params.cursor.as_deref() else {
            return Start {
                cursor: head,
                truncated: false,
            };
        };
        let Some(mut cursor) = requested
            .parse::<i64>()
            .ok()
            .filter(|cursor| (0..=head).contains(cursor))
        else {
            return Start {
                cursor: head,
                truncated: true,
            };
        };
        let mut truncated = match repository
            .purged_after(server, &self.params.name, cursor)
            .await
        {
            Ok(purged) => purged,
            Err(error) => {
                tracing::warn!(error = %error, "event retention mark unreadable; the stream reports truncated");
                true
            },
        };
        if let Some(max_age) = self.params.max_age_ms {
            let floor = Utc::now() - Duration::from_millis(max_age);
            if let Ok(Some(skipped)) = repository
                .skipped_before(server, &self.params.name, cursor, floor)
                .await
            {
                cursor = skipped;
                truncated = true;
            }
        }
        Start { cursor, truncated }
    }

    fn lifetime(&self) -> Duration {
        let max = self.hub.config.max_stream_lifetime;
        self.context.token_exp().map_or(max, |expiry| {
            let left = expiry.saturating_sub(Utc::now().timestamp());
            max.min(Duration::from_secs(u64::try_from(left).unwrap_or(0)))
        })
    }

    fn subscription(&self) -> EventSubscription<'_> {
        EventSubscription {
            name: &self.params.name,
            arguments: &self.params.arguments,
            user: self.context.user.as_ref(),
        }
    }

    fn user_id(&self) -> Option<&UserId> {
        self.context.user.as_ref().map(|user| &user.id)
    }
}

async fn send(ctx: &RequestContext<RoleServer>, notification: ServerNotification) -> bool {
    ctx.peer.send_notification(notification).await.is_ok()
}
