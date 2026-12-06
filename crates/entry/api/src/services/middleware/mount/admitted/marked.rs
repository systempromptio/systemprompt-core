//! The split a token-gated set's routes take inside the member's gate when
//! the gate names the mark its verified requests carry.
//!
//! [`split_marked`] layers each route of a group with [`MarkSplit`]: the
//! route becomes two services over the one handler the router matched, the
//! route as it stands and the same route behind the gate's inner user
//! protection (`layers::user_checked`). A request carrying the mark sealed to
//! the plan's gate verifier takes the first; every other request takes the
//! second, so it meets the context middleware, the authorization gate and the
//! set's request-context layers in the order the enumerating mount applies
//! them. The choice is made after routing and before either service runs, so
//! a request is routed once, its path parameters are extracted once, and it
//! reaches the handler through exactly one of the two services.
//!
//! The inner protection may carry only what the user check applies: a
//! policy, a context and the layers that read the request context. Any other
//! protection on it refuses the mount as an unbound gate.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::convert::Infallible;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::Router;
use axum::extract::Request;
use axum::response::Response;
use axum::routing::{MethodRouter, Route, any_service};
use futures_util::future::BoxFuture;
use systemprompt_extension::RouteProtection;
use systemprompt_extension::reserved::WEB_ROOT_BASE_PATH;
use systemprompt_extension::router::{BasePath, TokenMark};
use tower::{Layer, Service, ServiceExt};

use crate::services::middleware::mount::layers::{user_checkable, user_checked};
use crate::services::middleware::mount::{MountError, MountLayers, check_coherence};
use crate::services::middleware::rate_limit::{LayerReach, layer_with};

pub(super) fn split_marked(
    router: Router,
    mark: TokenMark,
    inner: &RouteProtection,
    layers: &MountLayers,
    (base, path): (BasePath, &str),
) -> Result<Router, MountError> {
    if !user_checkable(inner) {
        return Err(MountError::TokenGateUnbound {
            path: path.to_owned(),
        });
    }
    check_coherence(inner, base.path())?;
    let split = MarkSplit {
        mark,
        inner: Arc::new(inner.clone()),
        layers: Arc::new(layers.clone()),
    };
    Ok(if base.path() == WEB_ROOT_BASE_PATH {
        layer_with(router.reset_fallback(), LayerReach::Routes, split)
    } else {
        layer_with(router, LayerReach::Router, split)
    })
}

#[derive(Clone)]
struct MarkSplit {
    mark: TokenMark,
    inner: Arc<RouteProtection>,
    layers: Arc<MountLayers>,
}

impl Layer<Route> for MarkSplit {
    type Service = MarkedRoute;

    fn layer(&self, route: Route) -> Self::Service {
        MarkedRoute {
            mark: self.mark,
            marked: route.clone(),
            unmarked: user_checked(any_service(route), &self.inner, &self.layers),
        }
    }
}

#[derive(Clone)]
struct MarkedRoute {
    mark: TokenMark,
    marked: Route,
    unmarked: MethodRouter,
}

impl Service<Request> for MarkedRoute {
    type Response = Response;
    type Error = Infallible;
    type Future = BoxFuture<'static, Result<Response, Infallible>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: Request) -> Self::Future {
        if self.mark.marks(request.extensions()) {
            Box::pin(self.marked.clone().oneshot(request))
        } else {
            Box::pin(self.unmarked.clone().oneshot(request))
        }
    }
}
