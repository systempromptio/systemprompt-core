//! [`RelayHttpExtension`] (`relay-http`): the relay's routes, its
//! sweeper and its hint listener.
//!
//! The member provides its own route state sealed: the provide fn reads the
//! deployment's token authority, the database and the background tasks,
//! builds one [`RelayHttpState`] (one hub per process), and starts the
//! revocation sweeper and the desktop hint listener on the background tasks.
//! Only this member's routes read that state. A second sealed provide answers
//! which account a phone's relay credential belongs to, which the kernel's
//! restricted-role gate asks.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_database::DbPool;
use systemprompt_extension::prelude::*;
use systemprompt_extension::router::DynCredentialAccounts;
use systemprompt_extension::{ProvideError, Resolved};
use systemprompt_manifest::services::root::ActiveServicesRoot;
use systemprompt_models::auth::TokenAuthority;
use systemprompt_relay::repository::listen_hints;
use systemprompt_relay::sweeper::RelaySweeper;
use systemprompt_relay::{PgRelayStore, RelayExtension, RelayStore};
use systemprompt_users::UserRepository;

use crate::accounts::UsersDirectory;
use crate::auth::DeviceAccounts;
use crate::mobile::branding::Branding;
use crate::mount::relay_routes;
use crate::state::RelayHttpState;

pub const RELAY_HTTP_EXTENSION: &str = "relay-http";

/// The member that contributes the relay's routes.
#[derive(Debug, Clone, Copy, Default)]
pub struct RelayHttpExtension;

impl Extension for RelayHttpExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: RELAY_HTTP_EXTENSION,
            name: "Relay HTTP",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        c.depends_on::<RelayExtension>()
            .provide_sealed(provide_state)
            .provide_sealed(provide_accounts)
            .routes(relay_routes());
        Ok(())
    }
}

fn provide_state(r: &Resolved<'_>) -> Result<RelayHttpState, ProvideError> {
    let database = r.get::<DbPool>()?;
    // Why: a context that serves no HTTP (the MCP host) holds no token
    // authority, and there the relay's routes are never mounted.
    let Some(authority) = r.optional::<Arc<dyn TokenAuthority>>() else {
        return Err(ProvideError::Withheld);
    };
    let branding = r
        .optional::<ActiveServicesRoot>()
        .map_or_else(Branding::default, |root| Branding::load(&root.path));
    let store = Arc::new(PgRelayStore::new(database.write_pool()));
    let shared: Arc<dyn RelayStore> = Arc::<PgRelayStore>::clone(&store);
    let accounts = Arc::new(UsersDirectory::new(UserRepository::new(&database)));
    let state = RelayHttpState::builder(shared, accounts, authority, r.tasks().clone())
        .branding(branding)
        .build()
        .map_err(|error| ProvideError::Failed(Box::new(error)))?;
    start_background(&state, &store);
    Ok(state)
}

fn provide_accounts(r: &Resolved<'_>) -> Result<DynCredentialAccounts, ProvideError> {
    let database = r.get::<DbPool>()?;
    let store: Arc<dyn RelayStore> = Arc::new(PgRelayStore::new(database.write_pool()));
    Ok(Arc::new(DeviceAccounts::new(&store)))
}

fn start_background(state: &RelayHttpState, store: &PgRelayStore) {
    if tokio::runtime::Handle::try_current().is_err() {
        tracing::warn!("no async runtime at provide time; the relay sweeper and hints are off");
        return;
    }
    let sweeper = RelaySweeper {
        store: Arc::clone(&state.store),
        hub: Arc::clone(&state.hub),
        audit: Arc::clone(&state.audit),
        clock: Arc::clone(&state.clock),
        poll: state.limits.revocation_poll,
    };
    state
        .tasks
        .spawn_cancellable("relay_revocations", move |token| sweeper.watch(token));
    let hub = Arc::clone(&state.hub);
    let pool = store.pool();
    state
        .tasks
        .spawn_cancellable("relay_desktop_hints", move |token| {
            listen_hints(hub, pool, token)
        });
}
