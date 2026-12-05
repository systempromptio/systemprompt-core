//! OAuth client management endpoints.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::client;
use super::core::OAuthRouteState;
use axum::Router;
use axum::routing::{delete, get, post, put};

pub fn router() -> Router<OAuthRouteState> {
    Router::new()
        .route("/", get(client::list::list_clients))
        .route("/", post(client::create::create_client))
        .route("/{client_id}", get(client::get::get_client))
        .route("/{client_id}", put(client::update::update_client))
        .route("/{client_id}", delete(client::delete::delete_client))
}
