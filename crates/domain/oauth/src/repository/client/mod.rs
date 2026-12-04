//! OAuth client repository: queries, mutations, relations, last-use stamping
//! and the identity plane's declared clients.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod declared;
mod first_party_web;
mod inserts;
mod last_used;
mod mutations;
mod queries;
mod relations;

pub use declared::{DeclaredClientRow, DeclaredClientWrite};

use sqlx::PgPool;
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{ClientId, UserId};

/// Which clients a listing covers: every client, or those one user owns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientOwnerScope {
    Every,
    OwnedBy(UserId),
}

impl ClientOwnerScope {
    fn owner(&self) -> Option<&str> {
        match self {
            Self::Every => None,
            Self::OwnedBy(owner) => Some(owner.as_str()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ClientRepository {
    pool: Arc<PgPool>,
    write_pool: Arc<PgPool>,
}

impl ClientRepository {
    pub fn new(db: &DbPool) -> Self {
        let pool = db.pool();
        let write_pool = db.write_pool();
        Self { pool, write_pool }
    }
}

#[derive(Debug, Clone)]
pub struct CreateClientParams {
    pub client_id: ClientId,
    pub owner_user_id: UserId,
    pub client_secret_hash: Option<String>,
    pub registration_token_hash: Option<String>,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub grant_types: Option<Vec<String>>,
    pub response_types: Option<Vec<String>>,
    pub scopes: Vec<String>,
    pub token_endpoint_auth_method: Option<String>,
    pub application_type: String,
    pub client_uri: Option<String>,
    pub logo_uri: Option<String>,
    pub contacts: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct UpdateClientParams {
    pub client_id: ClientId,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub grant_types: Option<Vec<String>>,
    pub response_types: Option<Vec<String>>,
    pub scopes: Vec<String>,
    pub token_endpoint_auth_method: Option<String>,
    pub client_uri: Option<String>,
    pub logo_uri: Option<String>,
    pub contacts: Option<Vec<String>>,
}
