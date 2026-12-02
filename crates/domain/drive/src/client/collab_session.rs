//! The live edit session routes (`/api/v1/documents/{id}/collab/*`): join,
//! push an update, leave, post a cursor and post awareness.
//!
//! Core's answers that ask something of the editor are typed in
//! [`CollabRefusal`]: a contended append (`429`, or `checkpoint_busy`) is
//! sent again after its delay; a closed session, a peer the session did not
//! assign or missing dependencies ask for a fresh join; a rejected update
//! carries core's reason; a `403` means the caller may no longer edit.
//! Updates go up as raw `application/octet-stream` bytes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use bytes::Bytes;
use chrono::Utc;
use reqwest::Method;
use serde::Serialize;
use systemprompt_identifiers::{DocumentEditSessionId, DocumentId};
use systemprompt_models::documents::{AwarenessCursor, AwarenessState};

use super::collab_wire::{
    CollabApplied, CollabAppliedJson, CollabAwarenessPosted, CollabJoinBody, CollabJoinMode,
    CollabJoined, CollabJoinedJson, CollabLeft, CollabLeftJson, FailureJson, SessionBody, decode,
    encode,
};
use super::{CONTENT_BODY, DriveClient};
use crate::error::{DriveError, classify, retry_after};
use crate::http::{Answer, Call, DEFAULT_TIMEOUT, Payload};

const JOIN: &str = "POST /api/v1/documents/{id}/collab/join";
const UPDATES: &str = "POST /api/v1/documents/{id}/collab/updates";
const LEAVE: &str = "POST /api/v1/documents/{id}/collab/leave";
const CURSOR: &str = "POST /api/v1/documents/{id}/collab/cursor";
const AWARENESS: &str = "POST /api/v1/documents/{id}/collab/awareness";
const DEFAULT_RETRY: Duration = Duration::from_millis(250);

/// Why a fresh join is needed before the session takes another update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejoinReason {
    SessionClosed,
    NotJoined,
    PeerNotAssigned,
    DependenciesMissing,
    CheckpointLeaseLost,
}

/// A collab route's refusal, typed by what the editor does next.
#[derive(Debug, thiserror::Error)]
pub enum CollabRefusal {
    #[error("{endpoint}: the update lost the append race; send it again")]
    Contended {
        endpoint: &'static str,
        retry_after: Duration,
    },
    #[error("{endpoint}: the session must be joined again")]
    Rejoin {
        endpoint: &'static str,
        reason: RejoinReason,
    },
    #[error("{endpoint}: the update was rejected")]
    Rejected {
        endpoint: &'static str,
        reason: Option<String>,
    },
    #[error("{endpoint}: the caller may no longer do this")]
    Revoked {
        endpoint: &'static str,
        error_key: Option<String>,
    },
    #[error("{endpoint}: a binary payload is not standard base64")]
    Garbled { endpoint: &'static str },
    #[error(transparent)]
    Drive(#[from] DriveError),
}

#[derive(Serialize)]
struct CollabCursorBody<'a> {
    session_id: &'a DocumentEditSessionId,
    cursor: &'a AwarenessCursor,
}

impl DriveClient {
    pub async fn collab_join(
        &self,
        id: &DocumentId,
        mode: CollabJoinMode,
    ) -> Result<CollabJoined, CollabRefusal> {
        let call = Call::new(
            Method::POST,
            self.document_url(id, &["collab", "join"])?,
            JOIN,
        )
        .json(&CollabJoinBody { mode })
        .map_err(DriveError::Client)?
        .limits(DEFAULT_TIMEOUT, CONTENT_BODY);
        let joined: CollabJoinedJson = self.collab_json(call, 200).await?;
        let garbled = || CollabRefusal::Garbled { endpoint: JOIN };
        Ok(CollabJoined {
            protocol: joined.protocol,
            session_id: joined.session_id,
            snapshot: decode(&joined.snapshot_b64).ok_or_else(garbled)?,
            version: decode(&joined.vv).ok_or_else(garbled)?,
            seq: joined.seq,
            head_revision: joined.head_revision,
            engine: joined.engine,
            wire_version: joined.wire_version,
            model: joined.model,
            model_version: joined.model_version,
            level: joined.level,
            peer_id: joined.peer_id,
        })
    }

    pub async fn collab_push(
        &self,
        id: &DocumentId,
        session: &DocumentEditSessionId,
        version: Option<&[u8]>,
        update: &[u8],
    ) -> Result<CollabApplied, CollabRefusal> {
        let mut url = self.document_url(id, &["collab", "updates"])?;
        url.query_pairs_mut()
            .append_pair("session_id", session.as_str());
        if let Some(version) = version {
            url.query_pairs_mut().append_pair("vv", &encode(version));
        }
        let call = Call::new(Method::POST, url, UPDATES)
            .payload(Payload::Raw(Bytes::copy_from_slice(update)))
            .limits(DEFAULT_TIMEOUT, CONTENT_BODY);
        let applied: CollabAppliedJson = self.collab_json(call, 200).await?;
        let garbled = || CollabRefusal::Garbled { endpoint: UPDATES };
        Ok(CollabApplied {
            seq: applied.seq,
            version: decode(&applied.vv).ok_or_else(garbled)?,
            missing: applied
                .missing_b64
                .map(|missing| decode(&missing).ok_or_else(garbled))
                .transpose()?,
        })
    }

    pub async fn collab_leave(
        &self,
        id: &DocumentId,
        session: &DocumentEditSessionId,
    ) -> Result<CollabLeft, CollabRefusal> {
        let call = Call::new(
            Method::POST,
            self.document_url(id, &["collab", "leave"])?,
            LEAVE,
        )
        .json(&SessionBody {
            session_id: session,
        })
        .map_err(DriveError::Client)?;
        let left: CollabLeftJson = self.collab_json(call, 200).await?;
        Ok(CollabLeft::from(left))
    }

    pub async fn collab_cursor(
        &self,
        id: &DocumentId,
        session: &DocumentEditSessionId,
        cursor: &AwarenessCursor,
    ) -> Result<(), CollabRefusal> {
        let call = Call::new(
            Method::POST,
            self.document_url(id, &["collab", "cursor"])?,
            CURSOR,
        )
        .json(&CollabCursorBody {
            session_id: session,
            cursor,
        })
        .map_err(DriveError::Client)?;
        self.collab_answer(call, 204).await.map(|_| ())
    }

    pub async fn collab_awareness(
        &self,
        id: &DocumentId,
        state: &AwarenessState,
    ) -> Result<CollabAwarenessPosted, CollabRefusal> {
        let url = self.document_url(id, &["collab", "awareness"])?;
        let call = Call::new(Method::POST, url, AWARENESS)
            .json(state)
            .map_err(DriveError::Client)?;
        self.collab_json(call, 200).await
    }

    async fn collab_json<T: serde::de::DeserializeOwned>(
        &self,
        call: Call,
        ok: u16,
    ) -> Result<T, CollabRefusal> {
        let endpoint = call.endpoint;
        let answer = self.collab_answer(call, ok).await?;
        Ok(super::decode(endpoint, &answer)?)
    }

    async fn collab_answer(&self, call: Call, ok: u16) -> Result<Answer, CollabRefusal> {
        let endpoint = call.endpoint;
        let answer = self.answer(call, &[ok, 400, 403, 409, 429]).await?;
        if answer.status == ok {
            return Ok(answer);
        }
        Err(refusal(endpoint, &answer))
    }
}

fn refusal(endpoint: &'static str, answer: &Answer) -> CollabRefusal {
    // Why: discard-ok: a body that is not error JSON still classifies by status.
    let body: FailureJson = serde_json::from_slice(&answer.body).unwrap_or_default();
    let rejoin = |reason| CollabRefusal::Rejoin { endpoint, reason };
    match (answer.status, body.error_key.as_deref()) {
        (429, _) | (409, Some("checkpoint_busy")) => CollabRefusal::Contended {
            endpoint,
            retry_after: body
                .retry_after_ms
                .map(Duration::from_millis)
                .or_else(|| retry_after(&answer.headers, Utc::now()))
                .unwrap_or(DEFAULT_RETRY),
        },
        (_, Some("session_closed")) => rejoin(RejoinReason::SessionClosed),
        (_, Some("not_joined")) => rejoin(RejoinReason::NotJoined),
        (_, Some("peer_not_assigned")) => rejoin(RejoinReason::PeerNotAssigned),
        (_, Some("update_dependencies_missing")) => rejoin(RejoinReason::DependenciesMissing),
        (_, Some("checkpoint_lease_lost")) => rejoin(RejoinReason::CheckpointLeaseLost),
        (400, Some("update_rejected")) => CollabRefusal::Rejected {
            endpoint,
            reason: body.details,
        },
        (403, key) => CollabRefusal::Revoked {
            endpoint,
            error_key: key.map(str::to_owned),
        },
        (status, _) => {
            CollabRefusal::Drive(classify(endpoint, status, &answer.headers, &answer.body))
        },
    }
}
