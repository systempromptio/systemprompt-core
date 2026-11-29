//! The environment a session's tools run in, and widening it.
//!
//! An `Unrestricted` session's tools reach the host. A confined session's
//! tools run under its recorded sandbox policy. In `Sandboxed`, a denial
//! becomes a request to widen that policy, asked of the user like any other
//! approval; an approved one is applied to this session only, within the
//! instance's ceiling, and recorded, and the call runs again under the wider
//! policy. A widening the ceiling does not cover is never asked, since no
//! answer could apply it; it and a refused one leave the denial standing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::environment::{
    ExecutionMode, SandboxDenial, SandboxEnvironment, SessionSandboxPolicy, SharedEnvironment,
    widening_request,
};
use crate::store::Session;
use crate::tools::ToolError;
use systemprompt_identifiers::engine::PermissionId;

use super::exec::Invocation;
use crate::run::events::{PermissionAsk, Reply};
use crate::run::start::record::{self, SandboxRecord};

pub const SANDBOX_WIDEN: &str = "sandbox_widen";

pub(super) struct Confinement {
    mode: ExecutionMode,
    sandbox: Option<(SandboxRecord, SessionSandboxPolicy)>,
}

impl Confinement {
    pub(super) fn of(session: &Session) -> Result<Self, String> {
        let mode = record::mode(session)?;
        if mode == ExecutionMode::Unrestricted {
            return Ok(Self {
                mode,
                sandbox: None,
            });
        }
        let stored = record::sandbox(session)?;
        let policy = stored.policy().map_err(|error| error.to_string())?;
        Ok(Self {
            mode,
            sandbox: Some((stored, policy)),
        })
    }

    pub(super) fn environment(&self) -> SharedEnvironment {
        match &self.sandbox {
            None => SharedEnvironment::default(),
            Some((_, policy)) => SharedEnvironment::new(Arc::new(SandboxEnvironment::checking(
                policy.current().clone(),
            ))),
        }
    }

    pub(super) async fn widen(
        &mut self,
        invocation: &Invocation<'_>,
        error: &ToolError,
    ) -> Option<SharedEnvironment> {
        let ToolError::Sandboxed { denial } = error else {
            return None;
        };
        if self.mode != ExecutionMode::Sandboxed {
            return None;
        }
        let (stored, policy) = self.sandbox.as_mut()?;
        let call_id = systemprompt_identifiers::CallId::new(invocation.call_id().as_str());
        let request = widening_request(denial, stored.context_id.clone(), call_id);
        if let Err(exceeds) = stored.ceiling.admits(&request.widening) {
            tracing::info!(error = %exceeds, "a widening above the instance ceiling was not asked");
            return None;
        }
        if !ask(invocation, denial, &request).await {
            return None;
        }
        if let Err(refused) = policy.apply(&request, &stored.ceiling) {
            tracing::info!(error = %refused, "an approved widening was not applied");
            return None;
        }
        stored.granted.push(request);
        let ctx = invocation.ctx;
        if let Err(error) = record::set_sandbox(&ctx.inner.db, &ctx.session.id, stored).await {
            tracing::warn!(session = %ctx.session.id, error = %error, "widening not recorded");
            return None;
        }
        Some(self.environment())
    }
}

async fn ask(
    invocation: &Invocation<'_>,
    denial: &SandboxDenial,
    request: &systemprompt_models::sessions::WidenPolicyRequest,
) -> bool {
    let ctx = invocation.ctx;
    let metadata = match serde_json::to_value(request) {
        Ok(metadata) => metadata,
        Err(error) => {
            tracing::warn!(error = %error, "a widening request could not be shown");
            return false;
        },
    };
    // Why: the widening itself is the pattern, so an "always" answer only
    // settles other pending asks for this same widening, never a different one.
    let title = ToolError::Sandboxed {
        denial: denial.clone(),
    }
    .to_string();
    let ask = PermissionAsk {
        id: PermissionId::mint(ctx.inner.store.ids()),
        session: ctx.session.id.clone(),
        call_id: invocation.call_id().clone(),
        tool: invocation.tool_name().to_owned(),
        permission: SANDBOX_WIDEN.to_owned(),
        patterns: vec![title.clone()],
        always: vec![title.clone()],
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
