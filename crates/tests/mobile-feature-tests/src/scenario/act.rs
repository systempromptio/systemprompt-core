//! The sign-in, session and instance steps, and the dispatch of the rest to
//! the feature steps.

use std::sync::Arc;

use systemprompt_mobile::{BrowserLauncher, ManagedConfig, SignIn, SignInOptions};
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::session::PubkeyResponse;
use systemprompt_models::notifications::CollapseKey;

use super::drive::{Drive, failed};
use super::step::Step;
use super::words::{ManagedWord, PathWord};

const REDIRECT: &str = "http://127.0.0.1:47123/callback";

impl Drive {
    pub(super) async fn step(&mut self, step: &Step) -> Result<(), String> {
        match step {
            Step::SignedIn => self.signed_in().await,
            Step::OpenSignIn { managed } => {
                let managed = match managed {
                    Some(word) => Some(self.managed(*word).await?),
                    None => None,
                };
                self.sign_in = Some(self.open_sign_in(managed)?);
                Ok(())
            },
            Step::EnterAddress { address } => {
                let address = address
                    .clone()
                    .unwrap_or_else(|| self.instance.base_url().to_owned());
                self.sign_in()?
                    .enter_address(address)
                    .await
                    .map_err(|e| failed(&e))
            },
            Step::ChoosePath { path } => self.choose(*path).await,
            Step::FollowBrowser => self.follow_browser().await,
            Step::PairingCode { code } => self
                .sign_in()?
                .pairing_code(code.clone())
                .await
                .map_err(|e| failed(&e)),
            Step::Restore => {
                let restored = self.open_sign_in(None)?;
                restored
                    .restore(self.instance.base_url().to_owned())
                    .await
                    .map_err(|e| failed(&e))?;
                self.restored = Some(restored);
                self.session = None;
                Ok(())
            },
            Step::AcceptKey => self.session_act(Act::AcceptKey).await,
            Step::AcceptChangedKey => self.session_act(Act::AcceptChangedKey).await,
            Step::Sync => self.session_act(Act::Sync).await,
            Step::SignOut => self.session_act(Act::SignOut).await,
            Step::Foreground => {
                self.app.foreground();
                Ok(())
            },
            Step::Background => {
                self.app.background();
                Ok(())
            },
            Step::RotateKey => {
                self.instance.rotate_manifest_key();
                Ok(())
            },
            Step::RefuseCredentials => {
                self.instance.refuse_credentials(true);
                Ok(())
            },
            Step::Raise {
                notification,
                category,
                collapse_key,
            } => {
                let key = CollapseKey::try_new(collapse_key.clone()).map_err(|e| e.to_string())?;
                let push = self
                    .instance
                    .raise(notification.as_ref().clone(), *category, key);
                self.raised.push(push);
                Ok(())
            },
            Step::Check { facts } => facts
                .iter()
                .try_for_each(|fact| self.check(fact).map_err(|e| format!("{fact:?}: {e}"))),
            _ => self.feature_step(step).await,
        }
    }

    async fn signed_in(&mut self) -> Result<(), String> {
        self.sign_in = Some(self.open_sign_in(None)?);
        let address = self.instance.base_url().to_owned();
        self.sign_in()?
            .enter_address(address)
            .await
            .map_err(|e| failed(&e))?;
        self.choose(PathWord::Browser).await?;
        self.follow_browser().await?;
        self.session_act(Act::AcceptKey).await?;
        self.app.feature_admission().map_err(|e| failed(&e))?;
        self.app.foreground();
        Ok(())
    }

    // Why: the key a console pins is the instance's own, read from the
    // route that serves it, as an administrator would copy it.
    async fn managed(&self, word: ManagedWord) -> Result<ManagedConfig, String> {
        let pinned_manifest_key = if word.pin_instance_key {
            let url = format!("{}{}", self.instance.base_url(), ApiPaths::BRIDGE_PUBKEY);
            let key: PubkeyResponse = reqwest::get(&url)
                .await
                .map_err(|e| e.to_string())?
                .json()
                .await
                .map_err(|e| e.to_string())?;
            Some(key.pubkey)
        } else {
            None
        };
        Ok(ManagedConfig {
            default_instance: Some(self.instance.base_url().to_owned()),
            pinned_manifest_key,
            other_instances_allowed: word.other_instances_allowed,
        })
    }

    fn open_sign_in(&self, managed: Option<ManagedConfig>) -> Result<Arc<SignIn>, String> {
        let options = SignInOptions {
            redirect: REDIRECT.to_owned(),
            device_name: Some("phone-1".to_owned()),
            managed,
            person: None,
        };
        let browser: Arc<dyn BrowserLauncher> = Arc::clone(&self.sheet) as _;
        self.app.sign_in(options, browser).map_err(|e| failed(&e))
    }

    async fn choose(&self, path: PathWord) -> Result<(), String> {
        self.sign_in()?
            .choose_path(path.path())
            .await
            .map_err(|e| failed(&e))
    }

    async fn follow_browser(&self) -> Result<(), String> {
        let url = self
            .sheet
            .take_last()
            .ok_or_else(|| "the browser sheet was never opened".to_owned())?;
        let response = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())?
            .get(&url)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let redirect = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| {
                format!(
                    "the sign-in page answered {} with no redirect",
                    response.status()
                )
            })?
            .to_owned();
        self.sign_in()?
            .browser_redirect(redirect)
            .await
            .map_err(|e| failed(&e))
    }

    async fn session_act(&mut self, act: Act) -> Result<(), String> {
        let session = self.session()?;
        let done = match act {
            Act::AcceptKey => session.accept_key().await,
            Act::AcceptChangedKey => session.accept_changed_key().await,
            Act::Sync => session.sync().await,
            Act::SignOut => session.sign_out().await,
        };
        done.map_err(|e| failed(&e))
    }
}

#[derive(Debug, Clone, Copy)]
enum Act {
    AcceptKey,
    AcceptChangedKey,
    Sync,
    SignOut,
}
