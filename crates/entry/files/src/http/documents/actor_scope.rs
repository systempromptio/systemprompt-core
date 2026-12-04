//! The middleware that runs every document and folder route as the actor
//! the request's credential proves.
//!
//! A first-party browser session is the person, and so is the UI session a
//! `person_ui` client holds; any other bearer token is an agent (see
//! [`systemprompt_documents::actor`]). A request that reaches
//! the routes without a context is refused `401`, and a browser-session
//! request on a router without the site configuration is a wiring fault
//! answered `500`.
//!
//! Two further refusals apply. A bearer-class token sent as the
//! session cookie (one the web login did not mint) is refused `401`, so the
//! cookie cannot carry anything but a browser session. And a request whose
//! session cookie authenticated it, which the browser marks cross-site
//! (`Sec-Fetch-Site`), or whose `Origin` is not the site's configured public
//! URL, is refused `403`, as is one carrying neither header: the person's
//! cookie acts only from the person's own pages. The check guards the
//! ambient cookie against cross-site request forgery, so it applies to cookie
//! transport only; a browser-session token presented in the `Authorization`
//! header is sent deliberately by its holder and is not subject to it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::{HeaderMap, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use systemprompt_documents::actor::request_actor;
use systemprompt_files::documents::agents::act_as;
use systemprompt_models::RequestContext;
use systemprompt_security::http::EdgeConfigView;

use crate::http::error::ApiHttpError;

pub async fn scope(request: Request, next: Next) -> Response {
    let Some(ctx) = request.extensions().get::<RequestContext>() else {
        return ApiHttpError::unauthorized("the request carries no authenticated context")
            .into_response();
    };
    if ctx.is_cookie_transport() && !ctx.is_browser_session() {
        return ApiHttpError::unauthorized(
            "the session cookie carries a token the web login did not issue",
        )
        .into_response();
    }
    if ctx.is_cookie_transport() {
        let Some(edge) = request.extensions().get::<Arc<EdgeConfigView>>() else {
            return ApiHttpError::internal(
                "document routes are mounted without the site configuration",
                "the EdgeConfigView extension is not installed",
            )
            .into_response();
        };
        if !same_origin(request.headers(), &site_origins(edge)) {
            return ApiHttpError::forbidden("a browser session acts only from this site's pages")
                .into_response();
        }
    }
    let actor = request_actor(ctx);
    act_as(actor, next.run(request)).await
}

fn site_origins(edge: &EdgeConfigView) -> Vec<String> {
    [Some(&edge.api_external_url), edge.advertise_url.as_ref()]
        .into_iter()
        .flatten()
        .filter_map(|raw| url::Url::parse(raw).ok())
        .map(|url| url.origin().ascii_serialization())
        .filter(|origin| origin != "null")
        .collect()
}

#[must_use]
pub fn same_origin(headers: &HeaderMap, site_origins: &[String]) -> bool {
    let fetch_site = headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok());
    if fetch_site.is_some_and(|site| site != "same-origin" && site != "none") {
        return false;
    }
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return fetch_site.is_some();
    };
    let origin = origin.trim_end_matches('/');
    if !site_origins.is_empty() {
        return site_origins
            .iter()
            .any(|site| site.eq_ignore_ascii_case(origin));
    }
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let origin_host = origin.split_once("://").map_or(origin, |(_, rest)| rest);
    !host.is_empty() && origin_host.eq_ignore_ascii_case(host)
}
