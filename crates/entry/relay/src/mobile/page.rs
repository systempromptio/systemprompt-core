//! The consent page and the error page, rendered server-side with no script.
//!
//! Every value from a request, the account or the theme is HTML-escaped. The
//! pages forbid framing, scripts and every origin but this one, and allow a
//! form to post only here and to redirect only to the app's callback scheme.
//! They are never cached and send no referrer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use super::branding::Branding;
use super::copy;
use crate::paths::{MOBILE_DECISION, full};

const CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src 'self'; \
     form-action 'self' systemprompt:; frame-ancestors 'none'; base-uri 'none'";

const STYLE: &str = "body{font-family:system-ui,sans-serif;margin:0}\
main{max-width:28rem;margin:3rem auto;padding:2rem}\
.logo{max-height:2.5rem;margin-bottom:1rem} form{display:inline}\
button{font-size:1rem;padding:.6rem 1.4rem;margin:.5rem .5rem 0 0;cursor:pointer}";

#[must_use]
pub fn escape(text: &str) -> String {
    text.chars()
        .fold(String::with_capacity(text.len()), |mut out, ch| {
            match ch {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&#39;"),
                other => out.push(other),
            }
            out
        })
}

fn fill(template: &str, device: &str, instance: &str, account: &str) -> String {
    let strong = |text: &str| format!("<strong>{}</strong>", escape(text));
    escape(template)
        .replace("%device%", &strong(device))
        .replace("%instance%", &strong(instance))
        .replace("%account%", &strong(account))
}

fn document(branding: &Branding, title: &str, body: &str) -> String {
    let logo = branding.logo.as_deref().map_or_else(String::new, |logo| {
        format!(
            r#"<img class="logo" src="{}" alt="{}">"#,
            escape(logo),
            escape(&branding.display_name)
        )
    });
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{title}</title><style>{STYLE} button{{border:1px solid {color}}} .allow{{background:{color}}}</style></head><body><main>{logo}<p>{instance}</p>{body}</main></body></html>"#,
        title = escape(title),
        color = branding.theme_color,
        instance = escape(&branding.display_name),
    )
}

fn respond(status: StatusCode, html: String) -> Response {
    let mut response = (status, Html(html)).into_response();
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, CSP),
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_FRAME_OPTIONS, "DENY"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

/// What the consent page names.
#[derive(Debug)]
pub struct Consent<'a> {
    pub branding: &'a Branding,
    pub device_name: &'a str,
    pub account: &'a str,
    pub request: &'a str,
}

#[must_use]
pub fn consent(page: &Consent<'_>) -> Response {
    let instance = &page.branding.display_name;
    let action = full(MOBILE_DECISION);
    let form = |decision: &str, label: &str| {
        format!(
            r#"<form method="post" action="{action}"><input type="hidden" name="request" value="{request}"><input type="hidden" name="decision" value="{decision}"><button type="submit" class="{decision}">{label}</button></form>"#,
            request = escape(page.request),
            label = escape(label),
        )
    };
    let body = format!(
        "<h1>{heading}</h1><p>{text}</p><p>{warning}</p>{allow}{deny}",
        heading = fill(
            copy::CONSENT_HEADING,
            page.device_name,
            instance,
            page.account
        ),
        text = fill(copy::CONSENT_BODY, page.device_name, instance, page.account),
        warning = escape(copy::CONSENT_WARNING),
        allow = form("allow", copy::ALLOW),
        deny = form("deny", copy::DENY),
    );
    respond(
        StatusCode::OK,
        document(page.branding, copy::CONSENT_TITLE, &body),
    )
}

#[must_use]
pub fn error(branding: &Branding, status: StatusCode, message: &str) -> Response {
    let body = format!(
        "<h1>{}</h1><p>{}</p>",
        escape(copy::ERROR_TITLE),
        escape(message)
    );
    respond(status, document(branding, copy::ERROR_TITLE, &body))
}
