//! The document item routes: listing, creating, importing, reading, writing,
//! exporting and the document's lifecycle.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::Method;

use super::{DOCUMENTS, Documents, RECENT_SIGN_IN, acting};
use crate::http::documents::{
    commits, content, export, import, items, lifecycle, listing, live, media, people, read,
    role_hold, schema, thumbnail,
};

pub(super) fn item_routes(documents: Documents) -> Documents {
    documents
        .route(Method::GET, "/", acting(listing::list), DOCUMENTS)
        .route(Method::POST, "/", acting(items::create), DOCUMENTS)
        .route(Method::POST, "/import", acting(import::import), DOCUMENTS)
        .route(
            Method::POST,
            "/held-writes/check",
            acting(role_hold::check),
            DOCUMENTS,
        )
        .route(Method::GET, "/schema", acting(schema::schema), DOCUMENTS)
        .route(Method::GET, "/{id}", acting(items::get), DOCUMENTS)
        .route(Method::HEAD, "/{id}", acting(items::get), DOCUMENTS)
        .route(Method::PATCH, "/{id}", acting(items::update), DOCUMENTS)
        .route(Method::DELETE, "/{id}", acting(items::delete), DOCUMENTS)
        .step_up(RECENT_SIGN_IN)
}

pub(super) fn item_content_routes(documents: Documents) -> Documents {
    documents
        .route(
            Method::GET,
            "/{id}/content",
            acting(content::read),
            DOCUMENTS,
        )
        .route(
            Method::HEAD,
            "/{id}/content",
            acting(content::read),
            DOCUMENTS,
        )
        .route(
            Method::PUT,
            "/{id}/content",
            acting(commits::write),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/edits",
            acting(commits::edits),
            DOCUMENTS,
        )
        .route(Method::GET, "/{id}/read", acting(read::read), DOCUMENTS)
        .route(
            Method::GET,
            "/{id}/thumbnail",
            acting(thumbnail::thumbnail),
            DOCUMENTS,
        )
        .route(
            Method::HEAD,
            "/{id}/thumbnail",
            acting(thumbnail::thumbnail),
            DOCUMENTS,
        )
        .route(Method::GET, "/{id}/live", acting(live::live), DOCUMENTS)
        .route(
            Method::POST,
            "/{id}/collab/awareness",
            acting(live::awareness),
            DOCUMENTS,
        )
}

pub(super) fn item_export_routes(documents: Documents) -> Documents {
    documents
        .route(
            Method::GET,
            "/{id}/export/docx",
            acting(export::docx),
            DOCUMENTS,
        )
        .route(
            Method::GET,
            "/{id}/export/markdown",
            acting(export::markdown),
            DOCUMENTS,
        )
        .route(Method::GET, "/{id}/media", acting(media::image), DOCUMENTS)
        .route(
            Method::POST,
            "/{id}/untrash",
            acting(lifecycle::untrash),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/copy",
            acting(lifecycle::copy),
            DOCUMENTS,
        )
        .route(Method::GET, "/people", acting(people::people), DOCUMENTS)
}
