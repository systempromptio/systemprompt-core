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
//! inside, so an approved widening is recorded for this session only, within
//! the instance's ceiling, and the call fails saying it takes effect when the
//! session's runtime is relaunched with the wider policy; it does not run the
//! call again. A widening the ceiling does not cover is never asked, since no
//! answer could apply it; it and a refused one leave the denial standing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::environment::{
    ExecutionMode, InstanceSandboxCeiling, PathAccess, PolicyWidening, SandboxEnvironment,
    SharedEnvironment, WidenPolicyRequest, widening_request,
};
use crate::store::Session;
use crate::tools::ToolError;
use systemprompt_identifiers::engine::PermissionId;

use super::exec::Invocation;
use crate::run::events::{PermissionAsk, Reply};
use crate::run::inner::Inner;
use crate::run::start::record::{self, SandboxRecord};
use crate::run::start::{ConfinementRefused, persist};

pub const SANDBOX_WIDEN: &str = "sandbox_widen";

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
    ceiling: InstanceSandboxCeiling,
}

pub(super) struct Confinement {
    mode: ExecutionMode,
    sandbox: Option<Confined>,
}

impl Confinement {
    // Why: Read from the store for each call, so a grant another call just made
    // Why: is seen.
    pub(super) async fn of(inner: &Inner, session: &Session) -> Result<Self, String> {
        let session = inner
            .session(&session.id)
            .await
            .map_err(|error| error.describe())?;
        let mode = effective_mode(inner, &session).await?;
        match mode {
            ExecutionMode::Unrestricted => Ok(Self {
                mode,
                sandbox: None,
            }),
            ExecutionMode::Remote => Err(ConfinementRefused::RemoteRole.to_string()),
            ExecutionMode::Sandboxed => {
                let (environment, process) = inner
                    .confined
                    .environment()
                    .map_err(|reason| reason.to_string())?;
                let stored = record::sandbox(&session)?;
                stored.in_effect(&process.policy, Some(&process.ceiling))?;
                Ok(Self {
                    mode,
                    sandbox: Some(Confined {
                        record: stored,
                        environment,
                        ceiling: process.ceiling,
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
        let request = widening_request(denial, confined.record.context_id.clone(), call_id);
        let pending = PendingRelaunch {
            denied: error.to_string(),
        };
        let recorded = confined.record.granted.iter();
        if recorded
            .map(|granted| &granted.widening)
            .any(|w| w == &request.widening)
        {
            return Some(pending);
        }
        for ceiling in [&confined.record.ceiling, &confined.ceiling] {
            if let Err(exceeds) = ceiling.admits(&request.widening) {
                tracing::info!(error = %exceeds, "a widening above the instance ceiling was not asked");
                return None;
            }
        }
        if !ask(invocation, &request).await {
            return None;
        }
        let ctx = invocation.ctx;
        let ceiling = Some(confined.ceiling.clone());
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
async fn effective_mode(inner: &Inner, session: &Session) -> Result<ExecutionMode, String> {
    if record::has_mode(session) {
        return record::mode(session);
    }
    let mut parent = session.parent_id.clone();
    while let Some(id) = parent {
        let above = inner.session(&id).await.map_err(|error| error.describe())?;
        if record::has_mode(&above) {
            return match record::mode(&above)? {
                ExecutionMode::Unrestricted => Ok(ExecutionMode::Unrestricted),
                _ => {
                    Err("a child of a confined session has no sandbox record of its own".to_owned())
                },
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
        metadata,
    };
    let reply = ctx
        .inner
        .asks
        .permission(&ctx.inner, ask, &ctx.cancel)
        .await;
    matches!(reply, Some(Reply::Once | Reply::Always))
}
