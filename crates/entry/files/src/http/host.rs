//! The process handles the document, upload, folder and public-link routes
//! read that the route-scoped resolution does not serve.
//!
//! The `files-http` member provides [`FilesHttpHost`] sealed after
//! governance ([`files_http_host`]), so it runs after the `users` member's
//! user provider, which the reference composition orders first. Without a
//! user provider the value is withheld and a warn names what is missing; a
//! route state that reads the host then fails closed at the mount.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_extension::router::ClientIpResolver;
use systemprompt_extension::{ProvideError, Resolved};
use systemprompt_manifest::Config;
use systemprompt_security::http::resolve_client_ip;
use systemprompt_traits::{DynUserProvider, UserProvider};

/// The handles the files routes read that their own scope cannot.
///
/// The user provider that resolves a caller's current roles, and the server's
/// one client-address resolver over the profile's trusted proxies.
#[derive(Clone)]
pub struct FilesHttpHost {
    pub users: Arc<dyn UserProvider>,
    pub client_ip: ClientIpResolver,
}

impl std::fmt::Debug for FilesHttpHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilesHttpHost").finish_non_exhaustive()
    }
}

pub fn files_http_host(r: &Resolved<'_>) -> Result<Arc<FilesHttpHost>, ProvideError> {
    let Some(users) = r.optional::<DynUserProvider>() else {
        tracing::warn!(users = false, "files-http host withheld");
        return Err(ProvideError::Withheld);
    };
    let config = r.get::<Arc<Config>>()?;
    Ok(Arc::new(FilesHttpHost {
        users,
        client_ip: Arc::new(move |headers, connect_info| {
            resolve_client_ip(headers, connect_info, &config.trusted_proxies)
        }),
    }))
}
