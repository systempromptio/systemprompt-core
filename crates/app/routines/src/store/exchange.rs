//! Driving a [`SyncPass`] over HTTP: the feed read to its end, then the outbox
//! sent in order.
//!
//! The exchange is a [`SyncExchange`], so a pass runs the same over the
//! instance ([`GovernedSync`](super::GovernedSync)) and over a fake in tests.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;

use super::{ChangesPage, PAGE, ROUTINES_PATH, SyncAnswer, SyncPass, SyncRequest, SyncSent};
use crate::model::RoutineId;

const ROUNDS: usize = 1_000;

/// One request to the routines API: method, path, query, `If-Match` and JSON
/// body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncCall {
    pub method: &'static str,
    pub path: String,
    pub query: Vec<(&'static str, String)>,
    pub if_match: Option<String>,
    pub body: Option<Vec<u8>>,
}

impl SyncCall {
    pub fn changes(since: Option<&str>) -> Self {
        let mut query = vec![("limit", PAGE.to_string())];
        if let Some(since) = since {
            query.push(("since", since.to_owned()));
        }
        Self {
            method: "GET",
            path: format!("{ROUTINES_PATH}/changes"),
            query,
            if_match: None,
            body: None,
        }
    }

    pub fn of(request: &SyncRequest) -> Result<Self, serde_json::Error> {
        let body = match request {
            SyncRequest::PutRoutine { body, .. } => Some(serde_json::to_vec(body)?),
            SyncRequest::PutRun { body, .. } => Some(serde_json::to_vec(body)?),
            SyncRequest::DeleteRoutine { .. } => None,
        };
        Ok(Self {
            method: request.method(),
            path: request.path(),
            query: Vec::new(),
            if_match: request.if_match(),
            body,
        })
    }
}

/// Carries one routines API call; `None` when Governance did not answer.
///
/// Held as `dyn SyncExchange`, hence `#[async_trait]`.
#[async_trait]
pub trait SyncExchange: Send + Sync {
    async fn exchange(&self, call: SyncCall) -> Option<SyncAnswer>;
}

/// What one pass did: the routines the feed changed, the operations sent, and
/// whether Governance stopped answering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub touched: Vec<RoutineId>,
    pub sent: usize,
    pub offline: bool,
}

pub async fn pull(pass: &mut SyncPass<'_>, exchange: &dyn SyncExchange) -> Option<Vec<RoutineId>> {
    let mut touched = Vec::new();
    for _ in 0..ROUNDS {
        let since = pass.since().map(str::to_owned);
        let answer = exchange
            .exchange(SyncCall::changes(since.as_deref()))
            .await?;
        if answer.status == 400 && since.is_some() {
            pass.cursor_refused();
            continue;
        }
        if answer.status != 200 {
            return None;
        }
        let page: ChangesPage = serde_json::from_slice(&answer.body).ok()?;
        touched.extend(pass.apply_page(&page));
        if !page.more {
            return Some(touched);
        }
    }
    Some(touched)
}

pub async fn push(
    pass: &mut SyncPass<'_>,
    exchange: &dyn SyncExchange,
) -> Result<(usize, bool), serde_json::Error> {
    let mut sent = 0;
    for _ in 0..ROUNDS {
        let Some((op, request)) = pass.next_request() else {
            return Ok((sent, false));
        };
        let answer = exchange.exchange(SyncCall::of(&request)?).await;
        match pass.settle(&op, answer.as_ref()) {
            SyncSent::Done => sent += 1,
            SyncSent::Again => {},
            SyncSent::Offline => return Ok((sent, true)),
        }
    }
    Ok((sent, false))
}

pub async fn sync_pass(
    pass: &mut SyncPass<'_>,
    exchange: &dyn SyncExchange,
) -> Result<SyncReport, serde_json::Error> {
    let Some(touched) = pull(pass, exchange).await else {
        return Ok(SyncReport {
            offline: true,
            ..SyncReport::default()
        });
    };
    pass.prepare();
    let (sent, offline) = push(pass, exchange).await?;
    Ok(SyncReport {
        touched,
        sent,
        offline,
    })
}
