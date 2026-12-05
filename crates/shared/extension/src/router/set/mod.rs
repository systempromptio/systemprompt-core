//! A member's routes at one base, built from typed handlers.
//!
//! [`RouteSet::at`] names the base, the route group and the state type `S`
//! every handler extracts; [`RouteSet::gateway`] names a closed gateway path
//! in place of the base, for a [`GatewayRouteDecl`]; [`RouteSetBuilder::route`]
//! adds one method and path with its [`RouteSpec`];
//! [`RouteSetBuilder::service`] nests one opaque service under a prefix,
//! recorded as a single [`RouteMethod::Any`] def, and
//! [`RouteSetBuilder::service_with`] does the same with a service built
//! from the set's state `S` when the set is materialised, so a member's
//! plane that needs its own provided values is mounted without a late cell. The
//! set stores the handlers type-erased; the API mount resolves `S` through its
//! hand-written [`FromState`] impl only after admission, and builds one router
//! per declared route so it can apply each route's own spec. A malformed path,
//! an unsupported method, an invalid extension base or a route naming a body
//! limit the set never registers is recorded on the set and refused when the
//! composition reads the member's contributions.
//!
//! A set also selects, from the kernel's closed vocabulary
//! (`router::decl`), the protection layers, the token gate, the response
//! contract, the mount conditions and the named body limits the API mount
//! applies around every route of the set ([`RouteSetBuilder::layer`] and the
//! builder methods beside it), and per route the step-up the mount applies
//! innermost on that route alone.
//!
//! [`GatewayRouteDecl`]: super::GatewayRouteDecl
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod extras;

use std::convert::Infallible;
use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::handler::Handler;
use axum::response::IntoResponse;
use axum::routing::MethodFilter;
use systemprompt_provider_contracts::MissingDependency;
use tower::Service;

use self::extras::{MaterializeWraps, Selected, StateLimit, StateWrap};
pub use self::extras::{RequestWrap, SetWraps, TokenMark, WrapFuture};
use super::base_ref::{BaseRef, GatewayPath};
use super::decl::NamedBodyLimit;
use super::shape::{BasePath, RouteDef, RouteMethod, RoutePath, RouteSpec, TypedSpec};
use crate::contribute::{ContributionError, FromState, Resolved};
use crate::protection::RouteGroup;

type Materialize =
    Arc<dyn Fn(&Resolved<'_>) -> Result<Vec<Router>, MissingDependency> + Send + Sync>;

type LateService<S> = Arc<dyn Fn(&S) -> Router + Send + Sync>;

enum Mounted<S> {
    Built(Router<S>),
    Late(LateService<S>),
}

pub struct RouteSet {
    base: BaseRef,
    group: RouteGroup,
    defs: Vec<RouteDef>,
    selected: Selected,
    materialize: Materialize,
    wraps: MaterializeWraps,
    error: Option<ContributionError>,
}

impl RouteSet {
    pub fn at<S: FromState + Clone>(base: BasePath, group: RouteGroup) -> RouteSetBuilder<S> {
        RouteSetBuilder {
            error: base.validate().err(),
            ..RouteSetBuilder::empty(BaseRef::Path(base), group)
        }
    }

    pub const fn gateway<S: FromState + Clone>(
        path: GatewayPath,
        group: RouteGroup,
    ) -> RouteSetBuilder<S> {
        RouteSetBuilder::empty(BaseRef::Gateway(path), group)
    }

    #[must_use]
    pub fn defs(&self) -> &[RouteDef] {
        &self.defs
    }

    #[must_use]
    pub const fn base(&self) -> BaseRef {
        self.base
    }

    #[must_use]
    pub const fn group(&self) -> RouteGroup {
        self.group
    }

    pub fn materialize(&self, r: &Resolved<'_>) -> Result<Vec<Router>, MissingDependency> {
        (self.materialize)(r)
    }

    pub(crate) const fn take_error(&mut self) -> Option<ContributionError> {
        self.error.take()
    }
}

impl std::fmt::Debug for RouteSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RouteSet")
            .field("base", &self.base)
            .field("group", &self.group)
            .field("defs", &self.defs)
            .field("selected", &self.selected)
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

pub struct RouteSetBuilder<S> {
    base: BaseRef,
    group: RouteGroup,
    routes: Vec<(RouteDef, Mounted<S>)>,
    selected: Selected,
    token_gate: Option<StateWrap<S>>,
    token_mark: Option<TokenMark>,
    contract: Option<StateWrap<S>>,
    named_limits: Vec<(NamedBodyLimit, StateLimit<S>)>,
    error: Option<ContributionError>,
}

impl<S> RouteSetBuilder<S> {
    const fn empty(base: BaseRef, group: RouteGroup) -> Self {
        Self {
            base,
            group,
            routes: Vec::new(),
            selected: Selected::none(),
            token_gate: None,
            token_mark: None,
            contract: None,
            named_limits: Vec::new(),
            error: None,
        }
    }
}

impl<S: FromState + Clone + Send + Sync + 'static> RouteSetBuilder<S> {
    pub fn route<H, T>(self, m: http::Method, p: &'static str, h: H, spec: RouteSpec) -> Self
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.push(m, p, h, (spec, None))
    }

    pub fn route_typed<H, T>(self, m: http::Method, p: &'static str, h: H, spec: TypedSpec) -> Self
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.push(m, p, h, (spec.spec, Some(spec.openapi)))
    }

    fn push<H, T>(
        mut self,
        m: http::Method,
        p: &'static str,
        h: H,
        (spec, openapi): (RouteSpec, Option<super::shape::OperationSpec>),
    ) -> Self
    where
        H: Handler<T, S>,
        T: 'static,
    {
        if self.error.is_some() {
            return self;
        }
        let Ok(filter) = MethodFilter::try_from(m.clone()) else {
            self.error = Some(ContributionError::UnsupportedMethod(m));
            return self;
        };
        let path = match RoutePath::parse(p) {
            Ok(path) => path,
            Err(error) => {
                self.error = Some(error);
                return self;
            },
        };
        let router = Router::new().route(path.as_str(), axum::routing::on(filter, h));
        let def = RouteDef {
            method: RouteMethod::One(m),
            path,
            spec,
            openapi,
        };
        self.routes.push((def, Mounted::Built(router)));
        self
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

    pub fn build(self) -> RouteSet {
        let (defs, routers): (Vec<RouteDef>, Vec<Mounted<S>>) = self.routes.into_iter().unzip();
        let error = self.error.or_else(|| {
            self.selected
                .unregistered_limit(&defs)
                .map(ContributionError::UnregisteredBodyLimit)
        });
        let materialize: Materialize = Arc::new(move |r: &Resolved<'_>| {
            let state = S::from_state(r)?;
            Ok(routers
                .iter()
                .map(|mounted| match mounted {
                    Mounted::Built(router) => router.clone().with_state::<()>(state.clone()),
                    Mounted::Late(build) => build(&state),
                })
                .collect())
        });
        RouteSet {
            base: self.base,
            group: self.group,
            defs,
            selected: self.selected,
            materialize,
            wraps: extras::materialize_wraps(
                extras::GateWraps {
                    gate: self.token_gate,
                    mark: self.token_mark,
                },
                self.contract,
                self.named_limits,
            ),
            error,
        }
    }
}

impl<S> std::fmt::Debug for RouteSetBuilder<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RouteSetBuilder")
            .field("base", &self.base)
            .field("group", &self.group)
            .field("routes", &self.routes.len())
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}
