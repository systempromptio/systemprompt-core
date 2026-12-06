//! The builder words that answer every method: the every-method route at a
//! parameterised path and the opaque service nested under a literal prefix.
//!
//! Both are recorded as a [`RouteMethod::Any`] def; the path tells them apart
//! ([`RouteDef::is_every_method`], [`RouteDef::is_service`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::convert::Infallible;
use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::handler::Handler;
use axum::response::IntoResponse;
use tower::Service;

use super::{Mounted, RouteSetBuilder};
use crate::contribute::{ContributionError, FromState};
use crate::router::base_ref::BaseRef;
use crate::router::shape::{RouteDef, RouteMethod, RoutePath, RouteSpec};

impl<S: FromState + Clone + Send + Sync + 'static> RouteSetBuilder<S> {
    pub fn route_any<H, T>(mut self, p: &'static str, h: H, spec: RouteSpec) -> Self
    where
        H: Handler<T, S>,
        T: 'static,
    {
        if self.error.is_some() {
            return self;
        }
        let path = match RoutePath::parse(p) {
            Ok(path) if path.is_parameterised() && !self.at_gateway() => path,
            Ok(_) => {
                self.error = Some(ContributionError::InvalidPath(p));
                return self;
            },
            Err(error) => {
                self.error = Some(error);
                return self;
            },
        };
        let router = Router::new().route(path.as_str(), axum::routing::any(h));
        let def = RouteDef {
            method: RouteMethod::Any,
            path,
            spec,
            openapi: None,
        };
        self.routes.push((def, Mounted::Built(router)));
        self
    }

    pub(super) const fn at_gateway(&self) -> bool {
        matches!(self.base, BaseRef::Gateway(_))
    }

    pub fn service<T>(self, prefix: &'static str, service: T, spec: RouteSpec) -> Self
    where
        T: Service<Request, Error = Infallible> + Clone + Send + Sync + 'static,
        T::Response: IntoResponse,
        T::Future: Send + 'static,
    {
        self.push_service(prefix, spec, |prefix| {
            Mounted::Built(Router::new().nest_service(prefix, service))
        })
    }

    pub fn service_with<T, F>(self, prefix: &'static str, build: F, spec: RouteSpec) -> Self
    where
        F: Fn(&S) -> T + Send + Sync + 'static,
        T: Service<Request, Error = Infallible> + Clone + Send + Sync + 'static,
        T::Response: IntoResponse,
        T::Future: Send + 'static,
    {
        self.push_service(prefix, spec, move |prefix| {
            Mounted::Late(Arc::new(move |state: &S| {
                Router::new().nest_service(prefix, build(state))
            }))
        })
    }

    fn push_service(
        mut self,
        prefix: &'static str,
        spec: RouteSpec,
        mount: impl FnOnce(&'static str) -> Mounted<S>,
    ) -> Self {
        if self.error.is_some() {
            return self;
        }
        let path = match RoutePath::parse(prefix) {
            Ok(path) if path.is_service_prefix() => path,
            Ok(_) => {
                self.error = Some(ContributionError::InvalidPath(prefix));
                return self;
            },
            Err(error) => {
                self.error = Some(error);
                return self;
            },
        };
        let def = RouteDef {
            method: RouteMethod::Any,
            path,
            spec,
            openapi: None,
        };
        self.routes.push((def, mount(prefix)));
        self
    }
}
