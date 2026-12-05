//! The wraps a set's state builds when it is mounted: the token gate, the
//! mark its verified requests carry, the response contract and the named body
//! limits, each bound to the set's resolved state.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::extract::Request;
use axum::http::Extensions;
use axum::middleware::Next;
use axum::response::Response;

use crate::router::decl::NamedBodyLimit;

pub type WrapFuture = Pin<Box<dyn Future<Output = Response> + Send>>;

pub type RequestWrap = Arc<dyn Fn(Request, Next) -> WrapFuture + Send + Sync>;

pub type TokenMark = fn(&Extensions) -> bool;

pub(super) fn marked<M: Send + Sync + 'static>(extensions: &Extensions) -> bool {
    extensions.get::<M>().is_some()
}

/// The token gate, the mark its verified requests carry, the response
/// contract and the named body limits of one set, bound to the set's resolved
/// state.
#[derive(Clone, Default)]
pub struct SetWraps {
    pub token_gate: Option<RequestWrap>,
    pub token_mark: Option<TokenMark>,
    pub contract: Option<RequestWrap>,
    pub named_limits: Vec<(NamedBodyLimit, usize)>,
}

impl SetWraps {
    #[must_use]
    pub fn named(&self, limit: NamedBodyLimit) -> Option<usize> {
        self.named_limits
            .iter()
            .find(|(name, _)| *name == limit)
            .map(|(_, bytes)| *bytes)
    }
}

impl std::fmt::Debug for SetWraps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetWraps")
            .field("token_gate", &self.token_gate.is_some())
            .field("token_mark", &self.token_mark.is_some())
            .field("contract", &self.contract.is_some())
            .field("named_limits", &self.named_limits)
            .finish()
    }
}
