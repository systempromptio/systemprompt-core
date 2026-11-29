//! What the person is asked when the runtime asks to widen its sandbox.
//!
//! The runtime writes the ask, so neither its title nor its patterns are
//! trusted. The launcher reads the request it would record from the ask,
//! settles its path, and rewrites the ask's title, patterns and metadata
//! from that settled request before the person sees it. The same request is
//! what the launcher records when the reply approves it, so the approval and
//! the record cannot differ.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::Value;
use systemprompt_engine::environment::{PathAccess, PolicyWidening, WidenPolicyRequest};
use systemprompt_engine::run::launcher::Launcher;
use systemprompt_engine::run::{PermissionAsk, SANDBOX_WIDEN};
use systemprompt_identifiers::ContextId;
use systemprompt_identifiers::engine::PermissionId;

fn render(widening: &PolicyWidening) -> (String, String) {
    match widening {
        PolicyWidening::Path { path, access } => {
            let access = match access {
                PathAccess::Read => "read",
                PathAccess::Write => "write",
            };
            let shown = path.as_path().display().to_string();
            (
                format!("Allow {access} access to {shown} for this session's sandbox"),
                shown,
            )
        },
        PolicyWidening::Destination(destination) => {
            let shown = format!("{}:{}", destination.host, destination.port);
            (
                format!("Allow connections to {shown} for this session's sandbox"),
                shown,
            )
        },
    }
}

// JSON: a `permission_asked` line of the runtime's event stream, rewritten
// in place. Returns the ask's id and the settled request it now shows, or
// nothing when the line is no widening ask of `context`.
pub fn bind_widening(
    context: &ContextId,
    value: &mut Value,
) -> Option<(PermissionId, WidenPolicyRequest)> {
    let ask = serde_json::from_value::<PermissionAsk>(value.get("ask")?.clone()).ok()?;
    if ask.permission != SANDBOX_WIDEN {
        return None;
    }
    let request = serde_json::from_value::<WidenPolicyRequest>(ask.metadata).ok()?;
    if &request.context_id != context {
        return None;
    }
    let settled = Launcher::settle_request(&request);
    let (title, pattern) = render(&settled.widening);
    let metadata = serde_json::to_value(&settled).ok()?;
    let shown = value.get_mut("ask")?;
    shown["title"] = Value::String(title);
    shown["patterns"] = Value::Array(vec![Value::String(pattern)]);
    shown["always"] = Value::Array(Vec::new());
    shown["metadata"] = metadata;
    Some((ask.id, settled))
}
