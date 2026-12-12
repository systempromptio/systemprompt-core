//! The routes a remote role's credential reaches.
//!
//! A credential whose caller purpose is a remote role's
//! (`remote-session:<context id>`) is its owner's token bound to one
//! session. Two gates refuse it everywhere but the routes the role's own
//! client calls, whatever the owner's permissions, so a role cannot issue an
//! API key or a device credential, change its owner's profile or provider
//! keys, read another session or decide a held call.
//!
//! On the routes behind the authorization gate the role reaches exactly
//! [`ROLE_ROUTES`], each by method and route template: the bridge discovery
//! document, the two governance hooks that check and record its own tool
//! calls, the read of its own recorded decisions, the plain health probe
//! (never the health detail, which reports the node), and an MCP server's
//! endpoint by the three methods its transport uses, and the Drive routes its
//! engine's Drive tools call: the document list, a document's detail and its
//! read view, the five writes the document routes hold for its owner
//! (create, update for a rename or a move, trash, propose an edit, comment),
//! and the check of a held write its engine makes before its owner is asked.
//! A document's place in those templates admits only a document id, so a
//! literal sibling route (`/people`, `/schema`, `/import`, the live-page
//! broker) is not reached through it; nothing else under the document,
//! folder or upload bases is reached, and the document routes then refuse a
//! role's write that names no held call its owner allowed. The gate only lets
//! the role arrive at that endpoint. Its bridge token holds its owner without
//! administrative reach (the `user` permission, the owner's roles without
//! `admin`). An external server refuses it at the proxy, since there it would
//! act with its owner's third-party credentials. On a managed server the
//! proxy checks the server's audience and required scopes against that
//! token, the ownership of a context it names and the MCP session's
//! principal, and evaluates each `tools/call` against the instance's
//! governance chain (deny rules, require-approval, rate rules), recording the
//! decision with the role's purpose: a deny is answered before the server,
//! and a call that needs its owner's approval (a require-approval verdict, or
//! a tool the server's tool policy marks `prompt`) is forwarded only when it
//! names the held call its owner allowed, which is spent once, or its session
//! holds a standing grant for the tool. A role names only its own session's
//! context. The server then applies its
//! scope check, its authorization hook and each tool's declared access to the
//! hop identity, which carries the role's purpose. Nothing else under the MCP
//! base is reached: not the registry, not the executions lookup, not a
//! server's OAuth discovery documents. The gateway surface
//! (`/v1` and the public gateway base) authenticates inside its handlers,
//! outside that gate, so the mount places [`role_gateway_gate`] over all of it:
//! the role reaches exactly [`ROLE_GATEWAY_ROUTES`], each by method and route
//! template: its sign-in exchange, the reads that name its account, profile,
//! manifest and model catalogue, the reads of its owner's entitled plugin
//! bundle files (where its agents come from; the handler serves only bundles
//! the caller is granted), the inference routes its engine calls, and the
//! page fetch the instance makes for its engine's `fetch` tool, since the
//! sandbox lets the role reach no other host. Anywhere
//! else on the gateway every credential the request carries (each value of
//! `x-systemprompt-authorization`, `Authorization` and `x-api-key`) is read
//! for its purpose (a token's signed claim, an API key's bound purpose) and
//! the request is refused when any one is a role's, so no second header can
//! carry a role past the gate to a handler that reads another; a key whose
//! purpose cannot be read is refused too. A request may carry two: a
//! `kind: caller` client names its systemprompt credential in
//! `x-systemprompt-authorization` and keeps its vendor key in
//! `Authorization`. The session's ingest and control travel over the role's
//! standard streams, not HTTP.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use axum::extract::{OriginalUri, Request};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use systemprompt_extension::router::DynGatewayKeyPurposes;
use systemprompt_identifiers::{DocumentId, JwtToken};
use systemprompt_models::api::ApiError;
use systemprompt_models::auth::{API_KEY_PREFIX, DynRequestAuthenticator};
use systemprompt_models::modules::ApiPaths;
use systemprompt_models::sessions::is_role_purpose;
use systemprompt_security::extraction::presented_credentials;

use crate::error::ApiHttpError;

pub const GATEWAY_COUNT_TOKENS: &str = "/v1/messages/count_tokens";

/// One gateway route a role reaches: its method and its route template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleGatewayRoute {
    pub method: Method,
    pub path: &'static str,
}

const fn get(path: &'static str) -> RoleGatewayRoute {
    RoleGatewayRoute {
        method: Method::GET,
        path,
    }
}

const fn post(path: &'static str) -> RoleGatewayRoute {
    RoleGatewayRoute {
        method: Method::POST,
        path,
    }
}

const fn delete(path: &'static str) -> RoleGatewayRoute {
    RoleGatewayRoute {
        method: Method::DELETE,
        path,
    }
}

const fn patch(path: &'static str) -> RoleGatewayRoute {
    RoleGatewayRoute {
        method: Method::PATCH,
        path,
    }
}

const DOCUMENT_PARAM: &str = "{document_id}";

pub const ROLE_ROUTES: [RoleGatewayRoute; 18] = [
    get(ApiPaths::WELLKNOWN_BRIDGE),
    post(ApiPaths::PUBLIC_HOOKS_GOVERN),
    get(ApiPaths::PUBLIC_HOOKS_DECISIONS),
    post(ApiPaths::PUBLIC_HOOKS_TRACK),
    get(ApiPaths::HEALTH),
    get(ApiPaths::HEALTH_ROOT),
    post(ApiPaths::MCP_SERVER_ENDPOINT_ROUTE),
    get(ApiPaths::MCP_SERVER_ENDPOINT_ROUTE),
    delete(ApiPaths::MCP_SERVER_ENDPOINT_ROUTE),
    get(ApiPaths::DOCUMENTS),
    get(ApiPaths::DOCUMENT_ROUTE),
    get(ApiPaths::DOCUMENT_READ_ROUTE),
    post(ApiPaths::DOCUMENTS),
    patch(ApiPaths::DOCUMENT_ROUTE),
    delete(ApiPaths::DOCUMENT_ROUTE),
    post(ApiPaths::DOCUMENT_EDITS_ROUTE),
    post(ApiPaths::DOCUMENT_COMMENTS_ROUTE),
    post(ApiPaths::DOCUMENT_HELD_WRITE_CHECK),
];

pub const ROLE_GATEWAY_ROUTES: [RoleGatewayRoute; 12] = [
    post(ApiPaths::BRIDGE_AUTH_PAT),
    get(ApiPaths::BRIDGE_AUTH_CAPABILITIES),
    get(ApiPaths::BRIDGE_PUBKEY),
    get(ApiPaths::BRIDGE_WHOAMI),
    get(ApiPaths::BRIDGE_PROFILE),
    get(ApiPaths::BRIDGE_MANIFEST),
    get(ApiPaths::BRIDGE_PLUGIN_FILE_ROUTE),
    get(ApiPaths::GATEWAY_MODELS),
    post(ApiPaths::GATEWAY_MESSAGES),
    post(GATEWAY_COUNT_TOKENS),
    post(ApiPaths::GATEWAY_CHAT_COMPLETIONS),
    post(ApiPaths::GATEWAY_FETCH),
];

#[must_use]
pub fn role_may_reach(method: &Method, path: &str) -> bool {
    ROLE_ROUTES
        .iter()
        .any(|route| route.method == *method && matches_template(route.path, path))
}

#[must_use]
pub fn role_may_reach_gateway(method: &Method, path: &str) -> bool {
    ROLE_GATEWAY_ROUTES
        .iter()
        .any(|route| route.method == *method && matches_template(route.path, path))
}

fn matches_template(template: &str, path: &str) -> bool {
    let mut wanted = template.split('/');
    let mut presented = path.split('/');
    loop {
        match (wanted.next(), presented.next()) {
            (None, None) => return true,
            (Some(rest), Some(segment)) if rest.starts_with("{*") => return !segment.is_empty(),
            (Some(param), Some(segment)) if param.starts_with('{') => {
                if !admits(param, segment) {
                    return false;
                }
            },
            (Some(literal), Some(segment)) if literal == segment => {},
            _ => return false,
        }
    }
}

fn admits(param: &str, segment: &str) -> bool {
    !segment.is_empty() && (param != DOCUMENT_PARAM || DocumentId::try_new(segment).is_ok())
}

/// What the gateway role gate reads a presented credential's purpose with.
#[derive(Clone, Debug)]
pub struct RoleGatewayGate {
    pub authenticator: DynRequestAuthenticator,
    pub key_purposes: Option<DynGatewayKeyPurposes>,
}

#[derive(Debug, thiserror::Error)]
#[error("no API-key purpose lookup is composed")]
struct NoKeyPurposes;

impl RoleGatewayGate {
    async fn purpose_of(&self, credential: &str) -> Result<Option<String>, ApiHttpError> {
        if !credential.starts_with(API_KEY_PREFIX) {
            return Ok(self
                .authenticator
                .signed_purpose(&JwtToken::new(credential)));
        }
        let keys = self.key_purposes.as_ref().ok_or_else(|| {
            ApiHttpError::from(
                ApiError::service_unavailable("the credential's purpose cannot be read")
                    .with_source(NoKeyPurposes),
            )
        })?;
        keys.purpose_of(credential).await.map_err(|source| {
            ApiHttpError::from(
                ApiError::service_unavailable("the credential's purpose cannot be read")
                    .with_source(source),
            )
        })
    }
}

pub(in crate::services::middleware) async fn refuse_role(
    gate: RoleGatewayGate,
    request: Request,
    next: Next,
) -> Response {
    let path = request
        .extensions()
        .get::<OriginalUri>()
        .map_or_else(|| request.uri().path(), |original| original.path())
        .to_owned();
    if role_may_reach_gateway(request.method(), &path) {
        return next.run(request).await;
    }
    for credential in presented_credentials(request.headers()) {
        match gate.purpose_of(&credential).await {
            Ok(Some(purpose)) if is_role_purpose(&purpose) => {
                tracing::warn!(
                    path,
                    "a remote role's credential was refused outside its gateway routes"
                );
                return ApiHttpError::forbidden(
                    "a remote role's credential does not reach this route",
                )
                .into_response();
            },
            Ok(_) => {},
            Err(error) => return error.into_response(),
        }
    }
    next.run(request).await
}

pub fn role_gateway_gate(router: Router, gate: &RoleGatewayGate) -> Router {
    let gate = gate.clone();
    router.layer(axum::middleware::from_fn(move |request, next| {
        refuse_role(gate.clone(), request, next)
    }))
}
