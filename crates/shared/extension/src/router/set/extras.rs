//! What a route set selects beyond its per-route specs, and the wraps its
//! state builds when it is mounted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Router;
use systemprompt_provider_contracts::MissingDependency;

use super::{RouteSet, RouteSetBuilder};
use crate::contribute::{FromState, Resolved};
use crate::protection::ProtectionLayer;
use crate::router::decl::{NamedBodyLimit, ResponseContract, RouteCondition, TokenGateDecl};

pub(super) type MaterializeWraps =
    Arc<dyn Fn(&Resolved<'_>) -> Result<SetWraps, MissingDependency> + Send + Sync>;

pub(super) type StateWrap<S> = Arc<dyn Fn(&S, Router) -> Router + Send + Sync>;

pub(super) type StateLimit<S> = Arc<dyn Fn(&S) -> usize + Send + Sync>;

pub type RouterWrap = Arc<dyn Fn(Router) -> Router + Send + Sync>;

#[derive(Debug)]
pub(super) struct Selected {
    layers: Vec<ProtectionLayer>,
    token_gate: Option<TokenGateDecl>,
    contract: Option<ResponseContract>,
    conditions: Vec<RouteCondition>,
    named_limits: Vec<NamedBodyLimit>,
}

impl Selected {
    pub(super) const fn none() -> Self {
        Self {
            layers: Vec::new(),
            token_gate: None,
            contract: None,
            conditions: Vec::new(),
            named_limits: Vec::new(),
        }
    }
}

/// The token gate, response contract and named body limits of one set, bound
/// to the set's resolved state.
#[derive(Clone, Default)]
pub struct SetWraps {
    pub token_gate: Option<RouterWrap>,
    pub contract: Option<RouterWrap>,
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
            .field("contract", &self.contract.is_some())
            .field("named_limits", &self.named_limits)
            .finish()
    }
}

fn bind<S: Send + Sync + 'static>(wrap: StateWrap<S>, state: S) -> RouterWrap {
    Arc::new(move |router| wrap(&state, router))
}

pub(super) fn materialize_wraps<S: FromState + Clone + Send + Sync + 'static>(
    token_gate: Option<StateWrap<S>>,
    contract: Option<StateWrap<S>>,
    named_limits: Vec<(NamedBodyLimit, StateLimit<S>)>,
) -> MaterializeWraps {
    Arc::new(move |r: &Resolved<'_>| {
        let state = S::from_state(r)?;
        Ok(SetWraps {
            token_gate: token_gate.clone().map(|wrap| bind(wrap, state.clone())),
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
    pub fn selects_anything(&self) -> bool {
        !self.selected.layers.is_empty()
            || self.selected.token_gate.is_some()
            || self.selected.contract.is_some()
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
    pub fn token_gated<F>(mut self, gate: TokenGateDecl, wrap: F) -> Self
    where
        F: Fn(&S, Router) -> Router + Send + Sync + 'static,
    {
        self.selected.token_gate = Some(gate);
        self.token_gate = Some(Arc::new(wrap));
        self
    }

    #[must_use]
    pub fn normalised<F>(mut self, contract: ResponseContract, wrap: F) -> Self
    where
        F: Fn(&S, Router) -> Router + Send + Sync + 'static,
    {
        self.selected.contract = Some(contract);
        self.contract = Some(Arc::new(wrap));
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
