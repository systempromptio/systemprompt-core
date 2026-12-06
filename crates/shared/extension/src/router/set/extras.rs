//! What a route set selects beyond its per-route specs, and the wraps its
//! state builds when it is mounted.
//!
//! A token gate and a response contract each carry a request middleware: a
//! function of the set's state, the request and the rest of the chain. The API
//! mount layers it at the place its word fixes; the member never receives a
//! router, so a wrap cannot add, remove or replace a route. A token gate may
//! also name the request extension its middleware inserts once it has
//! verified the token ([`RouteSetBuilder::token_gated_marking`]): the mount
//! lets a request carrying it past the gate's inner user protection. The gate
//! removes any such mark the request already carries before its middleware
//! runs, so only its own verification can set it. The mark
//! is a [`VerifiedMark`] sealed to the gate's verifier, and one sealed to
//! another verifier is refused when the set is read. A step-up names
//! the route declared just before it; selected with no route declared, it is
//! recorded on the set and refused when the composition reads it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::sync::Arc;

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;
use systemprompt_provider_contracts::MissingDependency;

use super::wraps::{RequestWrap, SetWraps, TokenMark, VerifiedMark, WrapFuture};
use super::{RouteSet, RouteSetBuilder};
use crate::contribute::{ContributionError, FromState, Resolved};
use crate::protection::ProtectionLayer;
use crate::router::decl::{
    NamedBodyLimit, ResponseContract, RouteCondition, StepUp, SubjectRate, TokenGateDecl,
};
use crate::router::shape::{BodyLimit, RouteDef, RouteMethod, RoutePath};

pub(super) type MaterializeWraps =
    Arc<dyn Fn(&Resolved<'_>) -> Result<SetWraps, MissingDependency> + Send + Sync>;

pub(super) type StateWrap<S> = Arc<dyn Fn(S, Request, Next) -> WrapFuture + Send + Sync>;

pub(super) type StateLimit<S> = Arc<dyn Fn(&S) -> usize + Send + Sync>;

pub(super) struct GateWrap<S> {
    wrap: StateWrap<S>,
    mark: Option<TokenMark>,
}

#[derive(Debug)]
pub(super) struct Selected {
    layers: Vec<ProtectionLayer>,
    token_gate: Option<TokenGateDecl>,
    contract: Option<ResponseContract>,
    conditions: Vec<RouteCondition>,
    named_limits: Vec<NamedBodyLimit>,
    step_ups: Vec<(RouteMethod, RoutePath, StepUp)>,
    subject_rate: Option<SubjectRate>,
}

impl Selected {
    pub(super) fn unregistered_limit(&self, defs: &[RouteDef]) -> Option<NamedBodyLimit> {
        defs.iter().find_map(|def| match def.spec.limits.body {
            BodyLimit::Named(limit) if !self.named_limits.contains(&limit) => Some(limit),
            BodyLimit::Default | BodyLimit::Agent | BodyLimit::Bytes(_) | BodyLimit::Named(_) => {
                None
            },
        })
    }

    pub(super) const fn none() -> Self {
        Self {
            layers: Vec::new(),
            token_gate: None,
            contract: None,
            conditions: Vec::new(),
            named_limits: Vec::new(),
            step_ups: Vec::new(),
            subject_rate: None,
        }
    }
}

fn bind<S: Clone + Send + Sync + 'static>(wrap: StateWrap<S>, state: S) -> RequestWrap {
    Arc::new(move |request, next| wrap(state.clone(), request, next))
}

fn state_wrap<S, F, Fut>(wrap: F) -> StateWrap<S>
where
    F: Fn(S, Request, Next) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Response> + Send + 'static,
{
    Arc::new(move |state, request, next| Box::pin(wrap(state, request, next)))
}

pub(super) fn materialize_wraps<S: FromState + Clone + Send + Sync + 'static>(
    token_gate: Option<GateWrap<S>>,
    contract: Option<StateWrap<S>>,
    named_limits: Vec<(NamedBodyLimit, StateLimit<S>)>,
) -> MaterializeWraps {
    Arc::new(move |r: &Resolved<'_>| {
        let state = S::from_state(r)?;
        Ok(SetWraps {
            token_gate: token_gate
                .as_ref()
                .map(|gate| bind(Arc::clone(&gate.wrap), state.clone())),
            token_mark: token_gate.as_ref().and_then(|gate| gate.mark),
            contract: contract.clone().map(|wrap| bind(wrap, state.clone())),
            named_limits: named_limits
                .iter()
                .map(|(name, read)| (*name, read(&state)))
                .collect(),
        })
    })
}

impl RouteSet {
    #[must_use]
    pub fn layers(&self) -> &[ProtectionLayer] {
        &self.selected.layers
    }

    #[must_use]
    pub const fn token_gate(&self) -> Option<TokenGateDecl> {
        self.selected.token_gate
    }

    #[must_use]
    pub const fn contract(&self) -> Option<ResponseContract> {
        self.selected.contract
    }

    #[must_use]
    pub fn conditions(&self) -> &[RouteCondition] {
        &self.selected.conditions
    }

    #[must_use]
    pub fn named_limits(&self) -> &[NamedBodyLimit] {
        &self.selected.named_limits
    }

    #[must_use]
    pub fn step_up(&self, def: &RouteDef) -> Option<StepUp> {
        self.selected
            .step_ups
            .iter()
            .find(|(method, path, _)| *method == def.method && *path == def.path)
            .map(|(_, _, step_up)| *step_up)
    }

    #[must_use]
    pub fn step_ups(&self) -> &[(RouteMethod, RoutePath, StepUp)] {
        &self.selected.step_ups
    }

    #[must_use]
    pub const fn subject_rate(&self) -> Option<SubjectRate> {
        self.selected.subject_rate
    }

    #[must_use]
    pub fn selects_core_only(&self) -> bool {
        self.selects_anything()
            || self.waits_on_provided()
            || self.shares_rate_scope()
            || self.defs.iter().any(|def| {
                def.spec.limits.rate.is_unthrottled()
                    || matches!(def.spec.limits.body, BodyLimit::Named(_))
                    || def.is_core_only_form()
            })
    }

    #[must_use]
    pub fn shares_rate_scope(&self) -> bool {
        self.defs
            .iter()
            .any(|def| def.spec.limits.rate.shared_scope.is_some())
    }

    #[must_use]
    pub fn waits_on_provided(&self) -> bool {
        self.selected
            .conditions
            .iter()
            .any(|condition| matches!(condition, RouteCondition::Provided(_)))
    }

    #[must_use]
    pub const fn selects_anything(&self) -> bool {
        !self.selected.layers.is_empty()
            || self.selected.token_gate.is_some()
            || self.selected.contract.is_some()
            || !self.selected.step_ups.is_empty()
            || self.selected.subject_rate.is_some()
    }

    pub fn materialize_wraps(&self, r: &Resolved<'_>) -> Result<SetWraps, MissingDependency> {
        (self.wraps)(r)
    }
}

impl<S: FromState + Clone + Send + Sync + 'static> RouteSetBuilder<S> {
    #[must_use]
    pub fn layer(mut self, layer: ProtectionLayer) -> Self {
        if !self.selected.layers.contains(&layer) {
            self.selected.layers.push(layer);
        }
        self
    }

    #[must_use]
    pub fn token_gated<F, Fut>(mut self, gate: TokenGateDecl, wrap: F) -> Self
    where
        F: Fn(S, Request, Next) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Response> + Send + 'static,
    {
        self.selected.token_gate = Some(gate);
        self.token_gate = Some(GateWrap {
            wrap: state_wrap(wrap),
            mark: None,
        });
        self
    }

    #[must_use]
    pub fn token_gated_marking<M, F, Fut>(self, gate: TokenGateDecl, wrap: F) -> Self
    where
        M: VerifiedMark,
        F: Fn(S, Request, Next) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Response> + Send + 'static,
    {
        let stripped = move |state: S, mut request: Request, next: Next| {
            request.extensions_mut().remove::<M>();
            wrap(state, request, next)
        };
        let mut gated = self.token_gated(gate, stripped);
        if M::VERIFIER != gate.verifier {
            gated.error = gated.error.or(Some(ContributionError::TokenMarkVerifier {
                mark: M::VERIFIER,
                gate: gate.verifier,
            }));
        }
        if let Some(wrap) = gated.token_gate.as_mut() {
            wrap.mark = Some(TokenMark::of::<M>());
        }
        gated
    }

    #[must_use]
    pub fn normalised<F, Fut>(mut self, contract: ResponseContract, wrap: F) -> Self
    where
        F: Fn(S, Request, Next) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Response> + Send + 'static,
    {
        self.selected.contract = Some(contract);
        self.contract = Some(state_wrap(wrap));
        self
    }

    #[must_use]
    pub const fn subject_rate(mut self, rate: SubjectRate) -> Self {
        self.selected.subject_rate = Some(rate);
        self
    }

    #[must_use]
    pub fn when(mut self, condition: RouteCondition) -> Self {
        if !self.selected.conditions.contains(&condition) {
            self.selected.conditions.push(condition);
        }
        self
    }

    #[must_use]
    pub fn step_up(mut self, step_up: StepUp) -> Self {
        let Some((def, _)) = self.routes.last() else {
            self.error = self.error.or(Some(ContributionError::StepUpWithoutRoute));
            return self;
        };
        let (method, path) = (def.method.clone(), def.path);
        self.selected
            .step_ups
            .retain(|(at, on, _)| *at != method || *on != path);
        self.selected.step_ups.push((method, path, step_up));
        self
    }

    #[must_use]
    pub fn named_limit<F>(mut self, limit: NamedBodyLimit, read: F) -> Self
    where
        F: Fn(&S) -> usize + Send + Sync + 'static,
    {
        self.selected.named_limits.retain(|name| *name != limit);
        self.selected.named_limits.push(limit);
        self.named_limits.retain(|(name, _)| *name != limit);
        self.named_limits.push((limit, Arc::new(read)));
        self
    }
}
