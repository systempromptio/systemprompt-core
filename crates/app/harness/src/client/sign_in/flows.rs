//! The three sign-in paths and the exchange each ends in.
//!
//! Choosing a path, the browser redirect (with the person's PKCE challenge
//! when the app names its `person_ui` client), the passkey answer, the pairing
//! code, the code redemption and the established session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::accounts::{PersonHold, PersonPkce};
use systemprompt_device::protocol::{OneTimeCode, Pat};
use systemprompt_identifiers::SessionToken;
use url::Url;

use super::discovery::{exchange_fault, fault_of};
use super::pkce::Pkce;
use super::platform::{PasskeyFailure, PasskeyResponse};
use super::state::{SignInFault, SignInPath, SignInStep};
use super::{Discovered, Flow, SignIn};
use crate::client::core::Phase;
use crate::client::session::{Session, SessionParts};

impl SignIn {
    pub(super) async fn choose(
        &self,
        flow: &mut Flow,
        path: SignInPath,
    ) -> Result<Option<Session>, SignInFault> {
        if !matches!(self.state().step, SignInStep::Options { .. }) || !self.paths().contains(&path)
        {
            return Err(SignInFault::OutOfStep);
        }
        let discovered = flow.discovered.as_ref().ok_or(SignInFault::OutOfStep)?;
        let step = match path {
            SignInPath::Browser => {
                let pkce = Pkce::generate();
                let mut url = discovered.device_link.clone();
                url.set_query(None);
                url.query_pairs_mut()
                    .append_pair("redirect", self.settings.redirect.as_str())
                    .append_pair("state", &pkce.state)
                    .append_pair("code_challenge", &pkce.challenge())
                    .append_pair("code_challenge_method", "S256");
                flow.pkce = Some(pkce);
                flow.person = None;
                if let Some(client) = &self.settings.person {
                    let person = PersonPkce::generate();
                    url = client.device_link_page(url, person.challenge());
                    flow.person = Some(person);
                }
                SignInStep::Browser { url }
            },
            SignInPath::Passkey => {
                let authority = self
                    .platform
                    .passkeys
                    .as_ref()
                    .ok_or(SignInFault::Passkey(PasskeyFailure::NotOffered))?;
                self.cell.update(|state| state.phase = Phase::Waiting);
                let request = authority
                    .begin(&discovered.base)
                    .await
                    .map_err(SignInFault::Passkey)?;
                SignInStep::Passkey { request }
            },
            SignInPath::PairingCode => SignInStep::Pairing,
        };
        self.cell.update(|state| {
            state.step = step;
            state.phase = Phase::Content;
        });
        Ok(None)
    }

    pub(super) async fn redirected(
        &self,
        flow: &mut Flow,
        redirect: &Url,
    ) -> Result<Option<Session>, SignInFault> {
        if !matches!(self.state().step, SignInStep::Browser { .. }) {
            return Err(SignInFault::OutOfStep);
        }
        let expected = flow.pkce.as_ref().ok_or(SignInFault::OutOfStep)?;
        let returned = |name: &str| {
            redirect
                .query_pairs()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
        };
        let registered = &self.settings.redirect;
        let same_target = redirect.scheme() == registered.scheme()
            && redirect.host_str() == registered.host_str()
            && redirect.port_or_known_default() == registered.port_or_known_default()
            && redirect.path() == registered.path();
        let state_matches = returned("state").is_none_or(|state| state == expected.state);
        let code = returned("code")
            .filter(|_| same_target && state_matches)
            .ok_or(SignInFault::ForeignRedirect)?;
        flow.pkce = None;
        let person = flow.person.take();
        let discovered = flow.discovered.as_ref().ok_or(SignInFault::OutOfStep)?;
        self.redeem(discovered, SignInPath::Browser, &code, person)
            .await
    }

    pub(super) async fn passkey_answered(
        &self,
        flow: &Flow,
        response: PasskeyResponse,
    ) -> Result<Option<Session>, SignInFault> {
        if !matches!(self.state().step, SignInStep::Passkey { .. }) {
            return Err(SignInFault::OutOfStep);
        }
        let discovered = flow.discovered.as_ref().ok_or(SignInFault::OutOfStep)?;
        let authority = self
            .platform
            .passkeys
            .as_ref()
            .ok_or(SignInFault::Passkey(PasskeyFailure::NotOffered))?;
        self.cell.update(|state| state.phase = Phase::Waiting);
        let code = authority
            .complete(&discovered.base, response)
            .await
            .map_err(SignInFault::Passkey)?;
        self.exchange(flow, SignInPath::Passkey, &code).await
    }

    pub(super) async fn paired(
        &self,
        flow: &Flow,
        code: &str,
    ) -> Result<Option<Session>, SignInFault> {
        if self.state().step != SignInStep::Pairing {
            return Err(SignInFault::OutOfStep);
        }
        self.exchange(flow, SignInPath::PairingCode, code.trim())
            .await
    }

    pub(super) async fn exchange(
        &self,
        flow: &Flow,
        path: SignInPath,
        code: &str,
    ) -> Result<Option<Session>, SignInFault> {
        let discovered = flow.discovered.as_ref().ok_or(SignInFault::OutOfStep)?;
        self.redeem(discovered, path, code, None).await
    }

    pub(super) async fn redeem(
        &self,
        discovered: &Discovered,
        path: SignInPath,
        code: &str,
        person: Option<PersonPkce>,
    ) -> Result<Option<Session>, SignInFault> {
        self.cell.update(|state| {
            state.step = SignInStep::Exchanging { path: Some(path) };
            state.phase = Phase::Waiting;
        });
        let code = OneTimeCode::new(code).map_err(|_empty| SignInFault::ForeignRedirect)?;
        let exchanged = discovered
            .instance
            .exchange_code(&code, self.settings.app.device_name.as_deref())
            .await
            .map_err(|error| exchange_fault(&error))?;
        let pat = exchanged.pat;
        self.platform
            .vault
            .keep(&discovered.facts.address, &pat)
            .map_err(SignInFault::Vault)?;
        let person = self
            .opened_person(discovered, &pat, person.zip(exchanged.ui_code))
            .await;
        self.establish(discovered, Some(path), &pat, person)
            .await
            .map(Some)
    }

    pub(super) async fn establish(
        &self,
        discovered: &Discovered,
        path: Option<SignInPath>,
        pat: &Pat,
        person: Option<PersonHold>,
    ) -> Result<Session, SignInFault> {
        self.cell.update(|state| {
            state.step = SignInStep::Exchanging { path };
            state.phase = Phase::Waiting;
        });
        let minted = discovered
            .instance
            .mint_session(pat, None)
            .await
            .map_err(|error| fault_of(&error))?;
        let mut phone = systemprompt_client::PhoneClient::new(
            discovered.base.as_str(),
            SessionToken::new(minted.jwt.expose().to_owned()),
        )
        .map_err(|_unusable| SignInFault::UnusableAddress)?;
        if let Some(fingerprint) = &self.settings.app.device_fingerprint {
            phone = phone.with_device_fingerprint(fingerprint.clone());
        }
        let session = Session::start(SessionParts {
            facts: discovered.facts.clone(),
            instance: discovered.instance.clone(),
            jwt: minted.jwt,
            phone,
            platform: self.platform.clone(),
            stream_policy: self.settings.stream_policy,
            features: self.settings.features.clone(),
            product_features: self.settings.product_features.clone(),
            sign_in: self.cell.clone(),
            paths: self.paths(),
            person,
        })
        .await;
        if let Some(established) = &self.established {
            established(&session);
        }
        self.cell.update(|state| {
            if state.step == (SignInStep::Exchanging { path }) {
                state.step = SignInStep::SignedIn;
                state.phase = Phase::Content;
                state.signed_out = None;
            }
        });
        Ok(session)
    }
}
