//! Who may call the session and approval routes.
//!
//! A remote role's credential (its caller purpose is `remote-session:...`)
//! reaches none of them: a role never reads its owner's sessions, starts
//! another, steers one or answers a held call, its own included. Any other
//! credential bound to a purpose (an agent run's, a workflow's) may read,
//! but a decision, a control command and a `Remote` start are a person's,
//! so they are refused to it too.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_agent_runs::remote::is_role_purpose;
use systemprompt_models::RequestContext;

use super::error::SessionsHttpError;

pub(super) fn not_a_role(req_ctx: &RequestContext) -> Result<(), SessionsHttpError> {
    if req_ctx.caller_purpose().is_some_and(is_role_purpose) {
        return Err(SessionsHttpError::AgentCredential(
            "reach the session routes",
        ));
    }
    Ok(())
}

pub(super) fn a_person(
    req_ctx: &RequestContext,
    act: &'static str,
) -> Result<(), SessionsHttpError> {
    if req_ctx.caller_purpose().is_some() {
        return Err(SessionsHttpError::AgentCredential(act));
    }
    Ok(())
}
