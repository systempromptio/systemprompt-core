//! Binding a chat session to the subject open in the working pane.
//!
//! The shell calls [`bind_work`] when the person opens a document, artifact,
//! fact, decision or notice beside a chat, and with `None` when they close
//! it. The bindings are the work extension's
//! ([`crate::members::work::WorkBindings`]): the agent is told what the
//! session works on, and a proposed Drive edit defaults to the bound document.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::engine::SessionId;
use systemprompt_models::work::WorkContext;

use crate::members::work::WorkBindings;

pub fn bind_work(bindings: &WorkBindings, session: &SessionId, work: Option<WorkContext>) {
    bindings.bind(session, work);
}
