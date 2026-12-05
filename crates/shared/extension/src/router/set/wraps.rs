//! The wraps a set's state builds when it is mounted: the token gate, the
//! mark its verified requests carry, the response contract and the named body
//! limits, each bound to the set's resolved state.
//!
//! A mark is a type sealed in this crate: [`VerifiedMark`] is implemented
//! only for the mark of a gate the kernel vocabulary names, and names that
//! gate's verifier, so the mount lets a request past a gate's inner user
//! protection only on the mark of that gate's own verifier, never on an
//! extension every request carries.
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

use crate::authz::HandlerVerifier;
use crate::router::decl::NamedBodyLimit;

pub type WrapFuture = Pin<Box<dyn Future<Output = Response> + Send>>;

pub type RequestWrap = Arc<dyn Fn(Request, Next) -> WrapFuture + Send + Sync>;

mod sealed {
    pub trait Sealed {}
}

/// The request extension a token gate inserts once it has verified its token,
/// sealed to the marks of the gates the kernel vocabulary names.
pub trait VerifiedMark: sealed::Sealed + Send + Sync + 'static {
    const VERIFIER: HandlerVerifier;
}

/// The mark a document upload token gate inserts, carrying the member's own
/// principal for the verified token.
#[derive(Debug, Clone)]
pub struct UploadTokenMark<P>(pub P);

impl<P> sealed::Sealed for UploadTokenMark<P> {}

impl<P: Send + Sync + 'static> VerifiedMark for UploadTokenMark<P> {
    const VERIFIER: HandlerVerifier = HandlerVerifier::DocumentUploadToken;
}

/// The mark a set's gate names: the verifier it is sealed to and the test for
/// its presence on a request.
#[derive(Clone, Copy)]
pub struct TokenMark {
    verifier: HandlerVerifier,
    present: fn(&Extensions) -> bool,
}

impl TokenMark {
    pub(super) const fn of<M: VerifiedMark>() -> Self {
        Self {
            verifier: M::VERIFIER,
            present: marked::<M>,
        }
    }

    #[must_use]
    pub const fn verifier(self) -> HandlerVerifier {
        self.verifier
    }

    #[must_use]
    pub fn marks(self, extensions: &Extensions) -> bool {
        (self.present)(extensions)
    }
}

impl std::fmt::Debug for TokenMark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenMark")
            .field("verifier", &self.verifier)
            .finish_non_exhaustive()
    }
}

fn marked<M: VerifiedMark>(extensions: &Extensions) -> bool {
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
