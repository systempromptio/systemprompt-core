//! Live pages: an HTML document's declared capabilities, and its MCP tool
//! calls run as the person viewing it.
//!
//! A live page never holds a credential and never reaches a server itself;
//! it asks the broker, and the broker runs the tool through a
//! [`LivePageTools`] seam as the viewer, so the viewer's per-tool access and
//! a connector's per-user OAuth apply exactly as for an agent's call. Every
//! call first passes one admission ([`admit`]): the viewer sees the
//! document, the page's manifest declares the server and the tool, the
//! operator's policy allows them, and the viewer has allowed the server for
//! this page. A tool that does not declare `readOnlyHint: true` also needs a
//! one-shot approval of that exact call. A read may be served from the
//! viewer's cache. Manifests, consents, approvals, cached reads and audit
//! rows live behind [`LivePageStore`]; a host without that storage binds
//! [`LivePagesStoreUnavailable`], under which no document is a live page.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod admit;
mod call;
mod live;
mod publish;
mod refusal;
mod store;
mod tools;
mod unavailable;

pub use admit::{ServerStanding, admit, consent_of, mcp_scope, scope_states, servers_in};
pub use call::{LivePageCall, approve, run_call};
pub use live::{LivePageServer, LivePages};
pub use publish::{MAX_PAGE_BYTES, admit_publish, is_whole_page};
pub use refusal::LivePageRefusal;
pub use store::{
    ApprovalKey, CachedCall, CallKey, ConsentRecord, LivePageStore, LivePageStoreError,
    StoredManifest, ToolCallAudit,
};
pub use tools::{ListedTool, LivePageTools};
pub use unavailable::{LivePageToolsUnavailable, LivePagesStoreUnavailable};
