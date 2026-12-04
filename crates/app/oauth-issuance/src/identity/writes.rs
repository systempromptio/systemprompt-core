//! Writing one resolved identity entity: a declared user or a declared OAuth
//! client, upserted on the apply transaction or released when its declaration
//! is gone.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_database::PlaneTransaction;
use systemprompt_extension::prelude::{ApplyOutcome, ConfigPlaneResult};
use systemprompt_identifiers::ClientId;
use systemprompt_oauth::repository::{ClientRepository, DeclaredClientWrite};
use systemprompt_users::{DeclaredUserWrite, UserRepository};

use super::IDENTITY_DIR;
use super::declaration::{ClientValue, UserValue};
use super::files::{backend, declared_secret_hash, invalid};
use super::secrets::IdentityClientSecrets;

#[derive(Clone, Copy)]
pub(super) struct Declared<'a> {
    pub(super) value: Option<&'a str>,
    pub(super) source: &'a str,
}

pub(super) async fn write_user(
    tx: &mut PlaneTransaction,
    email: &str,
    value: Option<&str>,
    source: &str,
    outcome: &mut ApplyOutcome,
) -> ConfigPlaneResult<()> {
    let Some(value) = value else {
        UserRepository::release_declared_on(tx, email)
            .await
            .map_err(backend)?;
        outcome.deleted += 1;
        return Ok(());
    };
    let user: UserValue = serde_json::from_str(value).map_err(backend)?;
    UserRepository::upsert_declared_on(
        tx,
        &DeclaredUserWrite {
            email,
            name: &user.name,
            account_kind: user.kind.as_str(),
            roles: &user.roles,
            status: user.status.as_str(),
            source,
        },
    )
    .await
    .map_err(backend)?;
    outcome.updated += 1;
    Ok(())
}

pub(super) async fn write_client(
    tx: &mut PlaneTransaction,
    secrets: Option<&IdentityClientSecrets>,
    client_id: ClientId,
    declared: Declared<'_>,
    outcome: &mut ApplyOutcome,
) -> ConfigPlaneResult<()> {
    let Declared { value, source } = declared;
    let Some(value) = value else {
        ClientRepository::release_declared_on(tx, &client_id)
            .await
            .map_err(backend)?;
        outcome.deleted += 1;
        return Ok(());
    };
    let client: ClientValue = serde_json::from_str(value).map_err(backend)?;
    let owner = UserRepository::find_id_by_email_on(tx, &client.owner)
        .await
        .map_err(backend)?
        .ok_or_else(|| {
            invalid(
                IDENTITY_DIR,
                &format_args!(
                    "oauth client {client_id}: owner {} is not a user; declare it under \
                     `users`",
                    client.owner
                ),
            )
        })?;
    let secret_hash = declared_secret_hash(secrets, &client_id, client.secret_key.as_deref())?;
    ClientRepository::upsert_declared_on(
        tx,
        &DeclaredClientWrite {
            client_id: &client_id,
            client_name: &client.name,
            owner_user_id: &owner,
            is_active: client.active,
            secret_key: client.secret_key.as_deref(),
            secret_hash: secret_hash.as_deref(),
            redirect_uris: &client.redirect_uris,
            grant_types: &client.grant_types,
            scopes: &client.scopes,
            person_ui: client.person_ui,
            source,
        },
    )
    .await
    .map_err(backend)?;
    ClientRepository::set_first_party_web_on(tx, &client_id, client.kind.is_first_party_web())
        .await
        .map_err(backend)?;
    outcome.updated += 1;
    Ok(())
}
