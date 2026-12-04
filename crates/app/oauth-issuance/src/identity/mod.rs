//! The `identity` config plane: `services/identity/*.yaml` projected into the
//! users, their roles and service accounts, and static OAuth clients.
//!
//! Every YAML file under `services/identity/` is one part of the declaration;
//! an entity declared in two files is refused. A user entity is keyed
//! `user:<email>` and carries its name, account kind (`person` or `service`,
//! so a service account is a declared user of kind `service`), roles (the
//! manual role grants) and status. An OAuth client entity is keyed
//! `oauth_client:<client_id>` and carries its name, owner (a user's email),
//! redirect URIs, grant types, scopes and the secrets-document key its secret
//! is read from; the secret itself never appears in the declaration or in a
//! row, only its bcrypt hash. API keys are not part of this plane.
//!
//! The plane reads and writes only the rows a declaration stamped
//! (`declared_source`), so users created by SSO, the console or the CLI are
//! never taken over or removed by an apply. Removing an entity from the files
//! releases its row: the stamp is cleared and the user or client deactivated.
//! A client's secret is hashed at write time from the custom secret its
//! `secret_key` names, read through [`IdentityClientSecrets`], the narrow
//! handle the identity member provides from the sealed secret store; the plane
//! context carries no secrets document, so a built-in secret (a signing key, a
//! database URL, a provider key) is never reachable as a client secret.
//! Rotating a secret is done by pointing `secret_key` at a new key, since the
//! declaration compares the key name, not the secret.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod declaration;
mod files;
mod first_party_web;
mod person_ui;
mod references;
mod secrets;
mod writes;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use async_trait::async_trait;
use systemprompt_database::PlaneTransaction;
use systemprompt_extension::prelude::{
    ApplyOutcome, ConfigPlane, ConfigPlaneResult, DeclaredEntities, DeclaredState, PlaneContext,
    PlaneSnapshot, PlaneTx, ResolvedEntities,
};
use systemprompt_identifiers::{ClientId, UserId};
use systemprompt_oauth::repository::ClientRepository;
use systemprompt_users::UserRepository;

use files::{backend, encode, invalid};
pub use files::{declared_entities, render_document};
pub use references::IdentitySecretReferences;
pub use secrets::IdentityClientSecrets;

use declaration::{
    CLIENT_PREFIX, ClientValue, DeclaredClientKind, USER_PREFIX, UserValue, client_key, user_key,
};
use writes::{Declared, write_client, write_user};

pub const IDENTITY_PLANE: &str = "identity";
pub const IDENTITY_DIR: &str = "identity";

#[derive(Debug, Clone, Copy, Default)]
pub struct IdentityPlane;

#[async_trait]
impl ConfigPlane for IdentityPlane {
    fn name(&self) -> &'static str {
        IDENTITY_PLANE
    }

    fn declared_path(&self) -> &'static str {
        IDENTITY_DIR
    }

    fn requires(&self) -> Vec<systemprompt_extension::StateRequirement> {
        Vec::new()
    }

    fn supports_scoped_apply(&self) -> bool {
        true
    }

    fn write_rank(&self, entity: &str) -> u8 {
        u8::from(entity.starts_with(CLIENT_PREFIX))
    }

    fn load_declared(&self, services_root: &Path) -> ConfigPlaneResult<Option<DeclaredState>> {
        Ok(declared_entities(services_root)?.map(|entities| {
            DeclaredState::from_entries(
                entities
                    .into_iter()
                    .map(|(key, entity)| (key, entity.value))
                    .collect(),
            )
        }))
    }

    fn sources(&self, services_root: &Path) -> ConfigPlaneResult<Option<DeclaredEntities>> {
        declared_entities(services_root)
    }

    async fn read_current(
        &self,
        _ctx: &PlaneContext<'_>,
        tx: &mut PlaneTx<'_>,
    ) -> ConfigPlaneResult<PlaneSnapshot> {
        let tx = tx.get::<PlaneTransaction>()?;
        let mut snapshot = PlaneSnapshot::new();
        for row in UserRepository::list_declared_on(tx)
            .await
            .map_err(backend)?
        {
            let value = match row.account_kind.parse() {
                Ok(kind) => encode(&UserValue {
                    name: row.name,
                    kind,
                    roles: declaration::sorted_unique(&row.roles),
                    status: row.status,
                })?,
                Err(_) => format!("{}:{}", row.account_kind, row.status),
            };
            snapshot.insert(user_key(&row.email), value);
        }
        let clients = ClientRepository::list_declared_on(tx)
            .await
            .map_err(backend)?;
        let owner_ids: Vec<UserId> = clients.iter().map(|c| c.owner_user_id.clone()).collect();
        let first_party_web: HashSet<ClientId> = ClientRepository::list_first_party_web_on(tx)
            .await
            .map_err(backend)?
            .into_iter()
            .collect();
        let owners: HashMap<UserId, String> = UserRepository::emails_by_ids_on(tx, &owner_ids)
            .await
            .map_err(backend)?
            .into_iter()
            .collect();
        for row in clients {
            let owner = owners
                .get(&row.owner_user_id)
                .cloned()
                .unwrap_or_else(|| row.owner_user_id.as_str().to_owned());
            let value = encode(&ClientValue {
                name: row.client_name,
                owner,
                redirect_uris: row.redirect_uris,
                grant_types: row.grant_types,
                scopes: row.scopes,
                secret_key: row.secret_key,
                active: row.is_active,
                person_ui: row.person_ui,
                kind: if first_party_web.contains(&row.client_id) {
                    DeclaredClientKind::FirstPartyWeb
                } else {
                    DeclaredClientKind::Standard
                },
            })?;
            snapshot.insert(client_key(&row.client_id), value);
        }
        Ok(snapshot)
    }

    async fn write(
        &self,
        ctx: &PlaneContext<'_>,
        tx: &mut PlaneTx<'_>,
        entities: &ResolvedEntities,
    ) -> ConfigPlaneResult<ApplyOutcome> {
        let secrets = ctx.find::<IdentityClientSecrets>();
        let tx = tx.get::<PlaneTransaction>()?;
        let mut outcome = ApplyOutcome::default();
        let (users, clients): (BTreeMap<_, _>, BTreeMap<_, _>) = entities
            .iter()
            .partition(|(key, _)| key.starts_with(USER_PREFIX));
        for (key, resolved) in users {
            let email = key.trim_start_matches(USER_PREFIX);
            let source = resolved.source.to_string();
            write_user(tx, email, resolved.value.as_deref(), &source, &mut outcome).await?;
        }
        for (key, resolved) in clients {
            let Some(client_id) = key.strip_prefix(CLIENT_PREFIX) else {
                return Err(invalid(
                    IDENTITY_DIR,
                    &format_args!("'{key}' is not an identity entity"),
                ));
            };
            let source = resolved.source.to_string();
            write_client(
                tx,
                secrets,
                ClientId::new(client_id),
                Declared {
                    value: resolved.value.as_deref(),
                    source: &source,
                },
                &mut outcome,
            )
            .await?;
        }
        Ok(outcome)
    }

    async fn export(
        &self,
        ctx: &PlaneContext<'_>,
        tx: &mut PlaneTx<'_>,
    ) -> ConfigPlaneResult<Option<String>> {
        let current = self.read_current(ctx, tx).await?;
        if current.is_empty() {
            return Ok(None);
        }
        self.render_declarations(&current).map(Some)
    }

    fn render_declarations(&self, entities: &PlaneSnapshot) -> ConfigPlaneResult<String> {
        render_document(entities)
    }
}
