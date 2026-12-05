//! The document review routes: the rendered views, comments, revisions and
//! proposals.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::Method;

use super::{DOCUMENTS, Documents, acting};
use crate::http::documents::{comments, history, proposals, rendered};

pub(super) fn view_routes(documents: Documents) -> Documents {
    documents
        .route(
            Method::GET,
            "/{id}/projection",
            acting(history::projection),
            DOCUMENTS,
        )
        .route(
            Method::GET,
            "/{id}/preview",
            acting(history::preview),
            DOCUMENTS,
        )
        .route(
            Method::GET,
            "/{id}/rendered",
            acting(rendered::rendered),
            DOCUMENTS,
        )
        .route(
            Method::HEAD,
            "/{id}/rendered",
            acting(rendered::rendered),
            DOCUMENTS,
        )
}

pub(super) fn comment_routes(documents: Documents) -> Documents {
    documents
        .route(
            Method::GET,
            "/{id}/comments",
            acting(comments::list),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/comments",
            acting(comments::create),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/comments/{comment_id}/resolve",
            acting(comments::resolve),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/comments/{comment_id}/reopen",
            acting(comments::reopen),
            DOCUMENTS,
        )
        .route(
            Method::PATCH,
            "/{id}/comments/{comment_id}",
            acting(comments::edit),
            DOCUMENTS,
        )
        .route(
            Method::DELETE,
            "/{id}/comments/{comment_id}",
            acting(comments::delete),
            DOCUMENTS,
        )
}

pub(super) fn proposal_routes(documents: Documents) -> Documents {
    documents
        .route(
            Method::GET,
            "/{id}/revisions",
            acting(history::revisions),
            DOCUMENTS,
        )
        .route(
            Method::GET,
            "/{id}/proposals",
            acting(proposals::list),
            DOCUMENTS,
        )
        .route(
            Method::GET,
            "/{id}/proposals/{pid}",
            acting(proposals::get),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/proposals/{pid}/accept",
            acting(proposals::accept),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/proposals/{pid}/reject",
            acting(proposals::reject),
            DOCUMENTS,
        )
}
