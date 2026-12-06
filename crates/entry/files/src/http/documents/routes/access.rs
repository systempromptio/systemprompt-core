//! The document access routes: access, agent cap, transfer, access requests,
//! grants, presence and locks.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::Method;

use super::{DOCUMENTS, Documents, RECENT_SIGN_IN, acting};
use crate::http::documents::{access, agent_cap, requests, sharing};

pub(super) fn access_routes(documents: Documents) -> Documents {
    documents
        .route(
            Method::GET,
            "/{id}/access",
            acting(access::access),
            DOCUMENTS,
        )
        .route(
            Method::GET,
            "/{id}/agent-cap",
            acting(agent_cap::get_document),
            DOCUMENTS,
        )
        .route(
            Method::PUT,
            "/{id}/agent-cap",
            acting(agent_cap::put_document),
            DOCUMENTS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::POST,
            "/{id}/transfer",
            acting(access::transfer),
            DOCUMENTS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::DELETE,
            "/{id}/grants/all",
            acting(access::revoke_all),
            DOCUMENTS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::GET,
            "/subject-kinds",
            acting(access::subject_kinds),
            DOCUMENTS,
        )
        .route(
            Method::GET,
            "/subjects",
            acting(access::subjects),
            DOCUMENTS,
        )
}

pub(super) fn grant_routes(documents: Documents) -> Documents {
    documents
        .route(
            Method::POST,
            "/{id}/access-requests",
            acting(requests::create),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/access-requests/{rid}/grant",
            acting(requests::grant),
            DOCUMENTS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::POST,
            "/{id}/access-requests/{rid}/decline",
            acting(requests::decline),
            DOCUMENTS,
        )
        .route(
            Method::GET,
            "/{id}/grants",
            acting(sharing::list_grants),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/grants",
            acting(sharing::share),
            DOCUMENTS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::DELETE,
            "/{id}/grants",
            acting(sharing::revoke),
            DOCUMENTS,
        )
        .step_up(RECENT_SIGN_IN)
        .route(
            Method::PUT,
            "/{id}/presence",
            acting(sharing::touch_presence),
            DOCUMENTS,
        )
        .route(
            Method::GET,
            "/{id}/presence",
            acting(sharing::presence),
            DOCUMENTS,
        )
        .route(
            Method::POST,
            "/{id}/lock",
            acting(sharing::acquire_lock),
            DOCUMENTS,
        )
        .route(
            Method::DELETE,
            "/{id}/lock",
            acting(sharing::release_lock),
            DOCUMENTS,
        )
}
