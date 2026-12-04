//! The environment a session's tools run in, and widening it.
//!
//! An `Unrestricted` session's tools reach the host. A `Sandboxed`
//! session's tools run only in a process its launcher confined with the
//! session's policy, through the sandbox's own environment for that process;
//! in any other process the call is refused, never run on the host. A
//! `Remote` session's tools never run in a local engine.
//!
//! In `Sandboxed`, a denial becomes a request to widen the policy, asked of
//! the user like any approval. The running sandbox cannot be widened from
//! inside: the ask travels out through the run's event stream, the user's
//! answer comes back through the session's launcher, which records an
//! approved widening in its own store, and the call fails saying it takes
//! effect when the session's runtime is relaunched with the wider policy; it
//! does not run the call again. This process only notes the approval in its
//! own copy of the record, for display. A widening the ceiling does not cover
//! is never asked, since no answer could apply it; it and a refused one leave
//! the denial standing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::environment::{
    ExecutionMode, PathAccess, PolicyWidening, SandboxEnvironment, SharedEnvironment,
    WidenPolicyRequest, widening_request,
};
use crate::tools::ToolError;
use systemprompt_identifiers::engine::PermissionId;
use systemprompt_models::session::Session;

use super::exec::Invocation;
use crate::run::error::EngineError;
use crate::run::events::{PermissionAsk, Reply};
use crate::run::inner::Inner;
use crate::run::start::record::{self, RecordError, SandboxRecord};
use crate::run::start::{ConfinementRefused, ProcessConfinement, persist};

pub const SANDBOX_WIDEN: &str = "sandbox_widen";

// Why: Why a session's tools cannot run in this process.
#[derive(Debug, thiserror::Error)]
pub(super) enum Unconfinable {
    #[error(transparent)]
    Session(#[from] Box<EngineError>),
    #[error(transparent)]
    Record(#[from] RecordError),
    #[error(transparent)]
    Refused(#[from] ConfinementRefused),
}

impl From<EngineError> for Unconfinable {
    fn from(error: EngineError) -> Self {
        Self::Session(Box::new(error))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "{denied}; the widening was granted for this session and takes effect when the session's \
     runtime is relaunched with its wider policy, so this call was not run again"
)]
pub(super) struct PendingRelaunch {
    denied: String,
}

struct Confined {
    record: SandboxRecord,
    environment: SandboxEnvironment,
    process: ProcessConfinement,
}

pub(super) struct Confinement {
    mode: ExecutionMode,
    sandbox: Option<Confined>,
}

impl Confinement {
    // Why: Read from the store for each call, so a grant another call just made
    // Why: is seen.
    pub(super) async fn of(inner: &Inner, session: &Session) -> Result<Self, Unconfinable> {
        let session = inner.session(&session.id).await?;
        let mode = effective_mode(inner, &session).await?;
        match mode {
            ExecutionMode::Unrestricted => Ok(Self {
                mode,
                sandbox: None,
            }),
            ExecutionMode::Remote => Err(ConfinementRefused::RemoteRole.into()),
            ExecutionMode::Sandboxed => {
                let (environment, process) = inner.confined.environment()?;
                let stored = record::sandbox(&session)?;
                if stored.context_id != process.context_id {
                    return Err(ConfinementRefused::OtherLaunch.into());
                }
                Ok(Self {
                    mode,
                    sandbox: Some(Confined {
                        record: stored,
                        environment,
                        process,
                    }),
                })
            },
        }
    }

    pub(super) fn environment(&self) -> SharedEnvironment {
        self.sandbox
            .as_ref()
            .map_or_else(SharedEnvironment::default, |confined| {
                SharedEnvironment::new(Arc::new(confined.environment.clone()))
            })
    }

    pub(super) async fn widen(
        &self,
        invocation: &Invocation<'_>,
        error: &ToolError,
    ) -> Option<PendingRelaunch> {
        let ToolError::Sandboxed { denial } = error else {
            return None;
        };
        if self.mode != ExecutionMode::Sandboxed {
            return None;
        }
        let confined = self.sandbox.as_ref()?;
        let call_id = systemprompt_identifiers::CallId::new(invocation.call_id().as_str());
        let request = widening_request(denial, confined.process.context_id.clone(), call_id);
        let pending = PendingRelaunch {
            denied: error.to_string(),
        };
        let recorded = confined
            .record
            .granted
            .iter()
            .chain(&confined.process.granted);
        if recorded
            .map(|granted| &granted.widening)
            .any(|w| w == &request.widening)
        {
            return Some(pending);
        }
        for ceiling in [&confined.record.ceiling, &confined.process.ceiling] {
            if let Err(exceeds) = ceiling.admits(&request.widening) {
                tracing::info!(error = %exceeds, "a widening above the instance ceiling was not asked");
                return None;
            }
        }
        if !ask(invocation, &request).await {
            return None;
        }
        let ctx = invocation.ctx;
        let ceiling = Some(confined.process.ceiling.clone());
        match persist::grant(&ctx.inner.db, &ctx.session.id, request, ceiling).await {
            Ok(Ok(_)) => Some(pending),
            Ok(Err(reason)) => {
                tracing::info!(session = %ctx.session.id, reason = %reason, "an approved widening was not applied");
                None
            },
            Err(error) => {
                tracing::warn!(session = %ctx.session.id, error = %error, "widening not recorded");
                None
            },
        }
    }
}

// Why: a child made before modes were copied has no record of its own; it is
// unconfined only when every session above it is.
async fn effective_mode(inner: &Inner, session: &Session) -> Result<ExecutionMode, Unconfinable> {
    if record::has_mode(session) {
        return Ok(record::mode(session)?);
    }
    let mut parent = session.parent_id.clone();
    while let Some(id) = parent {
        let above = inner.session(&id).await?;
        if record::has_mode(&above) {
            return match record::mode(&above)? {
                ExecutionMode::Unrestricted => Ok(ExecutionMode::Unrestricted),
                _ => Err(RecordError::NoChildRecord.into()),
            };
        }
        parent = above.parent_id;
    }
    Ok(ExecutionMode::Unrestricted)
}

fn title(widening: &PolicyWidening) -> String {
    match widening {
        PolicyWidening::Path { path, access } => {
            let verb = match access {
                PathAccess::Read => "read",
                PathAccess::Write => "read and write",
            };
            format!(
                "Let this session {verb} {} and everything beneath it, from its next relaunch",
                path.as_path().display()
            )
        },
        PolicyWidening::Destination(destination) => format!(
            "Let this session connect to {}:{}, from its next relaunch",
            destination.host, destination.port
        ),
    }
}

async fn ask(invocation: &Invocation<'_>, request: &WidenPolicyRequest) -> bool {
    let ctx = invocation.ctx;
    let metadata = match serde_json::to_value(request) {
        Ok(metadata) => metadata,
        Err(error) => {
            tracing::warn!(error = %error, "a widening request could not be shown");
            return false;
        },
    };
    let title = title(&request.widening);
    // Why: a widening is never answered for later asks; with no "always"
    // patterns an Always reply grants this one widening only.
    let ask = PermissionAsk {
        id: PermissionId::mint(ctx.inner.store.ids()),
        session: ctx.session.id.clone(),
        call_id: invocation.call_id().clone(),
        tool: invocation.tool_name().to_owned(),
        permission: SANDBOX_WIDEN.to_owned(),
        patterns: vec![title.clone()],
        always: Vec::new(),
        title,
        // Why: what the engine applies if this is allowed is the widening
        // request itself, so the ask carries it as its input too.
        input: metadata.clone(),
        metadata,
        target: None,
    };
    let reply = ctx
        .inner
        .asks
        .permission(&ctx.inner, ask, &ctx.cancel)
        .await;
    matches!(reply, Some(Reply::Once | Reply::Always))
}
