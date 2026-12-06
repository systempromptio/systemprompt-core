//! A remote role's writes through the document routes, held for its owner.
//!
//! A remote role's credential (caller purpose `remote-session:<context id>`)
//! acts on the Drive through these routes. Each of its writes a route maps to
//! a [`DriveWrite`] (create from a template, rename, move, trash, comment on
//! a node, propose an edit;
//! [`MAPPED`](systemprompt_extension::router::role_hold::MAPPED)) runs only
//! once the held-call ledger spends the allow of the held call the request
//! names in the [`HELD_CALL_HEADER`] header, for the role's own session and
//! owner, the engine's server and the write's tool, and the digest of the write
//! the route rebuilt from the request; the route refuses the write otherwise
//! (`403`, the ledger's reason as the error key). A request that names no
//! held call is refused `approval_missing`, one the route can express as no
//! `DriveWrite` (an extra field, a multipart create, a landing edit) is
//! refused `write_not_holdable`, and a host without the ledger refuses
//! every role write `approval_unavailable`.
//!
//! Before the ledger is asked, the document layer judges the write with the
//! decision the write itself runs (`DocumentService::admit_drive_write`): a
//! write the access rules or the agent policy refuse this role (a trash or
//! move with no `Trash` or `Administer` capability, say) is refused with
//! the document layer's own refusal and the allow stays unspent; an agent
//! policy refusal of this real write records its hard-rule deny decision. A
//! role that cannot read the document gets the not-found a read gets.
//!
//! The allow is spent before the write runs, so a write that fails then
//! (a stale base, a name taken, a rule that changed since the check) has
//! used it: that failure is answered `409` [`HELD_WRITE_FAILED`] instead of
//! its own error, so the role knows the allow is gone and asks its owner
//! again (`HeldWrite`).
//!
//! `POST /held-writes/check` (`check`) answers, before a role's owner is
//! asked about a write, whether the document layer would let that write reach
//! its hold: it takes the [`DriveWrite`] the owner would be shown and runs
//! the same caller resolution, the same role checks that need no held call
//! (a credential naming a session, a host with the ledger) and the same
//! decision (`DocumentService::check_drive_write`), so it answers `204` or
//! the refusal the write would get. An allowed write records nothing, an
//! agent policy refusal records nothing, and a refusal of the authorization
//! hook is recorded as the write's own would be. It opens no
//! hold and spends no allow. A caller that is not a role is judged the same
//! way. A role may send it
//! ([`ROLE_PROBES`](systemprompt_extension::router::role_hold::ROLE_PROBES));
//! it is not a held write.
//!
//! A role's request to any other write route is refused before its handler
//! ([`refuse_unmapped`](systemprompt_extension::router::role_hold::refuse_unmapped)
//! on the document routes and, as the kernel's `ProtectionLayer::RoleHold`,
//! on the folder route set, where no route maps;
//! [`refuse_role_writes`](systemprompt_extension::router::role_hold::refuse_role_writes)
//! on the upload and live-page routes, which map none). A write route added
//! later inside `documents::router` is held or refused, never open; a router
//! nested or merged beside it after its `route_layer` carries its own guard.
//! Reads pass, and so does every request of any other caller.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::{Extension, Json};
use systemprompt_documents::http::error::{DocumentsHttpError, DocumentsResult};
use systemprompt_extension::router::role_hold::NOT_HOLDABLE;
use systemprompt_identifiers::{CallId, McpServerId, McpToolName};
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;
use systemprompt_models::sessions::{
    DriveWrite, ENGINE_SERVER, HELD_CALL_HEADER, HELD_WRITE_FAILED, is_role_purpose, role_context,
};
use systemprompt_traits::{HeldCallAdmission, HeldCallClaim, HeldHolder};

use super::DocumentsState;
use super::caller::{Caller, caller};

#[must_use]
pub(super) struct HeldWrite(bool);

impl HeldWrite {
    pub(super) fn settle<T, E>(self, ran: Result<T, E>) -> DocumentsResult<T>
    where
        E: Into<DocumentsHttpError> + std::fmt::Debug,
    {
        match ran {
            Ok(done) => Ok(done),
            Err(error) if self.0 => {
                tracing::warn!(
                    ?error,
                    "a remote role's write failed after its allow was spent"
                );
                Err(ApiError::conflict(
                    "the write failed after its approval was used, so that approval is spent; ask the owner again",
                )
                .with_error_key(HELD_WRITE_FAILED)
                .into())
            },
            Err(error) => Err(error.into()),
        }
    }
}

fn unavailable() -> DocumentsHttpError {
    refused(
        "approval_unavailable",
        "the write's approval could not be checked",
    )
}

fn refused(reason: &str, message: &str) -> DocumentsHttpError {
    tracing::warn!(reason, "a remote role's Drive write was refused");
    ApiError::forbidden(message).with_error_key(reason).into()
}

pub(super) async fn admit(
    state: &DocumentsState,
    req_ctx: &RequestContext,
    who: &Caller,
    headers: &HeaderMap,
    write: Option<DriveWrite>,
) -> DocumentsResult<HeldWrite> {
    let Some(purpose) = req_ctx.caller_purpose().filter(|p| is_role_purpose(p)) else {
        return Ok(HeldWrite(false));
    };
    let Some(context_id) = role_context(purpose) else {
        return Err(no_session());
    };
    let Some(write) = write else {
        return Err(refused(
            NOT_HOLDABLE,
            "a remote role may send only the Drive writes its owner can be asked about",
        ));
    };
    let Some(call_id) = held_call(headers) else {
        return Err(refused(
            "approval_missing",
            "a remote role's Drive write must name its allowed held call",
        ));
    };
    let Some(held) = state.held.as_ref() else {
        return Err(unavailable());
    };
    if let Err(error) = state
        .service
        .admit_drive_write(&who.user, &write, &who.trace)
        .await
    {
        tracing::warn!(
            %error,
            tool = write.tool(),
            "a remote role's held Drive write was refused by the document access rules"
        );
        return Err(error.into());
    }
    let arguments = match serde_json::to_value(&write) {
        Ok(arguments) => arguments,
        Err(error) => {
            tracing::warn!(%error, "a remote role's held write could not be encoded");
            return Err(unavailable());
        },
    };
    let server = McpServerId::new(ENGINE_SERVER);
    let tool = McpToolName::new(write.tool());
    let claim = HeldCallClaim {
        holder: HeldHolder::Session(&context_id),
        owner: req_ctx.user_id(),
        call_id: Some(&call_id),
        server: &server,
        tool: &tool,
        arguments: &arguments,
    };
    match held.ledger().admit(claim).await {
        Ok(HeldCallAdmission::Spent) => Ok(HeldWrite(true)),
        Ok(HeldCallAdmission::Standing) => Ok(HeldWrite(false)),
        Ok(HeldCallAdmission::Refused(refusal)) => Err(refused(
            refusal.reason(),
            "this write needs its owner's approval, and it names no allowed held call for it",
        )),
        Err(error) => {
            tracing::warn!(%error, "the held-call ledger could not be read");
            Err(unavailable())
        },
    }
}

fn no_session() -> DocumentsHttpError {
    refused(
        "approval_other_session",
        "the role's credential names no session",
    )
}

pub(super) async fn check(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    body: Result<Json<DriveWrite>, JsonRejection>,
) -> DocumentsResult<StatusCode> {
    let who = caller(&state, &req_ctx).await?;
    let Json(write) = body?;
    if let Some(purpose) = req_ctx.caller_purpose().filter(|p| is_role_purpose(p)) {
        if role_context(purpose).is_none() {
            return Err(no_session());
        }
        if state.held.is_none() {
            return Err(unavailable());
        }
    }
    state
        .service
        .check_drive_write(&who.user, &write, &who.trace)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn held_call(headers: &HeaderMap) -> Option<CallId> {
    let raw = headers.get(HELD_CALL_HEADER)?.to_str().ok()?;
    CallId::try_new(raw.to_owned()).ok()
}
