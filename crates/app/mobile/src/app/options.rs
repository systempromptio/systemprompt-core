//! How this app signs in, and the operator's `person_ui` client a browser
//! sign-in also asks the person's UI session for.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::client::PersonUiClient;
use systemprompt_identifiers::ClientId;

use super::ManagedConfig;

/// How this app signs in.
///
/// `redirect` is the address the browser sheet returns to (the app's custom
/// scheme or verified link); `managed` is the configuration a
/// device-management console gives the app, read by the app from the
/// platform and passed in unchanged, or none when nothing manages it.
/// `person` is the operator's `person_ui` client for this app; with it, a
/// browser sign-in also opens the person's UI session.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignInOptions {
    pub redirect: String,
    pub device_name: Option<String>,
    pub managed: Option<ManagedConfig>,
    pub person: Option<PersonSignIn>,
}

/// The `person_ui` client this app signs the person in as.
///
/// It must match a client the instance's operator declared: a public client
/// whose redirect is the app's private-use scheme (for example
/// `io.systemprompt.app:/oauth/person`) and which declares `scope`. The
/// redirect is never followed by the browser; the instance only compares it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PersonSignIn {
    pub client_id: String,
    pub redirect_uri: String,
    pub scope: String,
}

impl PersonSignIn {
    pub(crate) fn client(&self) -> PersonUiClient {
        PersonUiClient {
            client_id: ClientId::new(self.client_id.trim()),
            redirect_uri: self.redirect_uri.trim().to_owned(),
            scope: self.scope.trim().to_owned(),
        }
    }
}
