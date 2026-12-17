//! The replica-shared window keyed by verified identity, which bounds a
//! caller's budget across every replica of the deployment.
//!
//! On routers that carry `with_auth` the identity comes from the
//! [`RequestContext`] in the request's extensions. A router that authenticates
//! inside its handlers never puts one there; it charges the same window
//! through [`super::bearer`], keyed by the signature-verified bearer token.
//!
//! A request is charged in memory and decided against this replica's unsent
//! hits plus the bucket total the database last reported; no request waits on
//! a write. [`GlobalWindow::flush`] adds the unsent hits to
//! `user_rate_limit_buckets` in one statement and learns each bucket's total,
//! so the hits other replicas recorded count against the caller from the next
//! flush on. A flush that fails keeps the hits unsent and the window keeps
//! counting locally: the limit bounds load, it does not authorize.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use systemprompt_identifiers::UserId;
use systemprompt_models::RequestContext;
use systemprompt_models::auth::UserType;
use systemprompt_users::{RateLimitHits, UserRateLimitBucketRepository};

pub(super) const GLOBAL_WINDOW_SECS: i64 = 10;

type WindowKey = (UserId, &'static str, DateTime<Utc>);

#[derive(Debug, Default, Clone, Copy)]
struct WindowCount {
    unsent: i64,
    recorded: i64,
}

#[derive(Debug)]
pub(super) struct GlobalWindow {
    buckets: Arc<UserRateLimitBucketRepository>,
    counts: Mutex<HashMap<WindowKey, WindowCount>>,
}

impl GlobalWindow {
    pub(super) fn new(buckets: Arc<UserRateLimitBucketRepository>) -> Self {
        Self {
            buckets,
            counts: Mutex::new(HashMap::new()),
        }
    }

    fn charge(&self, user_id: &UserId, scope: &'static str, start: DateTime<Utc>) -> i64 {
        let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
        let count = counts.entry((user_id.clone(), scope, start)).or_default();
        count.unsent += 1;
        let total = count.recorded + count.unsent;
        drop(counts);
        total
    }

    pub(super) async fn flush(&self, now: DateTime<Utc>) -> systemprompt_users::Result<()> {
        let current = window_start(now);
        let unsent: Vec<(WindowKey, i64)> = {
            let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
            counts.retain(|(_, _, start), _| *start >= current);
            counts
                .iter()
                .filter(|(_, count)| count.unsent > 0)
                .map(|(key, count)| (key.clone(), count.unsent))
                .collect()
        };
        if unsent.is_empty() {
            return Ok(());
        }
        let batch: Vec<RateLimitHits> = unsent
            .iter()
            .map(|((user_id, scope, start), hits)| RateLimitHits {
                user_id: user_id.clone(),
                scope: (*scope).to_owned(),
                window_start: *start,
                hits: *hits,
            })
            .collect();
        let totals: HashMap<(UserId, String, DateTime<Utc>), i64> = self
            .buckets
            .add_hits(&batch)
            .await?
            .into_iter()
            .map(|total| ((total.user_id, total.scope, total.window_start), total.hits))
            .collect();
        let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
        for (key, sent) in unsent {
            let Some(count) = counts.get_mut(&key) else {
                continue;
            };
            count.unsent -= sent;
            if let Some(total) = totals.get(&(key.0.clone(), key.1.to_owned(), key.2)) {
                count.recorded = *total;
            }
        }
        drop(counts);
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(super) struct GlobalUserLimit {
    pub(super) window: Arc<GlobalWindow>,
    pub(super) scope: &'static str,
    pub(super) budget: i64,
}

fn window_start(now: DateTime<Utc>) -> DateTime<Utc> {
    let secs = now.timestamp();
    let start = secs - secs.rem_euclid(GLOBAL_WINDOW_SECS);
    DateTime::from_timestamp(start, 0).unwrap_or(now)
}

fn too_many_requests(now: DateTime<Utc>, start: DateTime<Utc>) -> Response {
    let elapsed = now.timestamp() - start.timestamp();
    let retry_after = (GLOBAL_WINDOW_SECS - elapsed).max(1);
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, retry_after.to_string())],
        "rate limit exceeded",
    )
        .into_response()
}

pub(super) async fn global_user_rate_limit(
    State(limit): State<GlobalUserLimit>,
    req: Request,
    next: Next,
) -> Response {
    let user_id = req
        .extensions()
        .get::<RequestContext>()
        .filter(|ctx| ctx.auth.user_type != UserType::Anon)
        .map(|ctx| ctx.user_id().clone());
    let Some(user_id) = user_id else {
        return next.run(req).await;
    };
    charge(&limit, &user_id, req, next).await
}

pub(super) async fn charge(
    limit: &GlobalUserLimit,
    user_id: &UserId,
    req: Request,
    next: Next,
) -> Response {
    let now = Utc::now();
    let start = window_start(now);
    let hits = limit.window.charge(user_id, limit.scope, start);
    if hits > limit.budget {
        tracing::debug!(
            user_id = %user_id,
            scope = limit.scope,
            hits,
            budget = limit.budget,
            "global user rate limit exceeded"
        );
        return too_many_requests(now, start);
    }
    next.run(req).await
}
