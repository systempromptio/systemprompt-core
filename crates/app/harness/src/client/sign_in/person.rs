//! The person's UI session a sign-in opens or restores beside the device's PAT.
//!
//! A browser sign-in that carried the person's PKCE challenge, and whose code
//! exchange returned a `ui_code`, opens the session through the device crate's
//! `PersonHold`, keeping its refresh token in the vault's person entry for the
//! instance. Any other sign-in of an app that names the client forgets an
//! entry an earlier one left. A restore finds a kept entry again. Without the
//! app's `person_ui` client, or when the instance redeems nothing, there is no
//! person session; that never fails the sign-in, and only the error kind is
//! logged.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_device::accounts::{PersonHold, PersonHoldParts, PersonPkce};
use systemprompt_device::protocol::{Pat, UiCode};

use super::vault::VaultPersonKeep;
use super::{Discovered, SignIn};

impl SignIn {
    pub(super) async fn opened_person(
        &self,
        discovered: &Discovered,
        pat: &Pat,
        grant: Option<(PersonPkce, UiCode)>,
    ) -> Option<PersonHold> {
        let parts = self.person_parts(discovered, pat)?;
        let Some((pkce, code)) = grant else {
            if let Err(error) = self.platform.vault.forget_person(&discovered.facts.address) {
                tracing::warn!(%error, "an earlier person session could not be forgotten");
            }
            return None;
        };
        match PersonHold::open(parts, pkce, code).await {
            Ok(hold) => Some(hold),
            Err(error) => {
                tracing::info!(%error, "no person session was opened");
                None
            },
        }
    }

    pub(super) fn restored_person(&self, discovered: &Discovered, pat: &Pat) -> Option<PersonHold> {
        self.person_parts(discovered, pat)
            .and_then(PersonHold::restore)
    }

    fn person_parts(&self, discovered: &Discovered, pat: &Pat) -> Option<PersonHoldParts> {
        let client = self.settings.person.clone()?;
        Some(PersonHoldParts {
            client,
            instance: discovered.instance.clone(),
            device: pat.clone(),
            keep: Arc::new(VaultPersonKeep::new(
                Arc::clone(&self.platform.vault),
                &discovered.facts.address,
            )),
        })
    }
}
