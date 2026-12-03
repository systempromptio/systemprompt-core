//! The preferences slice: the user's own settings on this device, the
//! facts a support request carries, and sign-out.
//!
//! Settings are kept by the app through the [`SettingsStore`] it hands
//! over; nothing here reaches the instance except sign-out.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_harness::client::preferences::{
    PreferenceStore, PreferenceStoreError, Preferences as Machine, PreferencesAction,
    PreferencesState, Settings, ThemeChoice,
};

use crate::app::{App, Feature};
use crate::error::MobileError;
use crate::features::{self, FeaturePhase, FeatureWatch};

#[uniffi::remote(Enum)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

#[uniffi::remote(Record)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub notifications: bool,
}

/// Why the app could not keep the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum SettingsStoreError {
    #[error("the settings could not be written")]
    Unwritable,
    #[error("the settings store did not answer")]
    Unanswered,
}

impl From<uniffi::UnexpectedUniFFICallbackError> for SettingsStoreError {
    fn from(_unexpected: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Unanswered
    }
}

/// Where the app keeps the user's settings on this device.
#[uniffi::export(with_foreign)]
pub trait SettingsStore: Send + Sync {
    fn load(&self) -> Option<Settings>;
    fn save(&self, settings: Settings) -> Result<(), SettingsStoreError>;
}

/// What a support request carries: versions, the instance and the features.
///
/// It holds no secret. `build` is the app's own version as it gave it in
/// [`crate::AppFacts`]; `core_version` the systemprompt-core release this
/// library was built from.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SupportFacts {
    pub build: String,
    pub core_version: String,
    pub harness_version: String,
    pub instance: String,
    pub admitted: Vec<Feature>,
}

/// The preferences' state.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PreferencesSnapshot {
    pub phase: FeaturePhase,
    pub settings: Settings,
    pub support: SupportFacts,
    pub save_failed: bool,
    pub signing_out: bool,
}

/// Told every state the preferences report, on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait PreferencesListener: Send + Sync {
    fn changed(&self, state: PreferencesSnapshot);
}

/// The preferences slice of the signed-in session.
#[derive(Debug, uniffi::Object)]
pub struct Preferences {
    machine: Machine,
    build: String,
}

struct AppStore(Arc<dyn SettingsStore>);

impl fmt::Debug for AppStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppStore").finish_non_exhaustive()
    }
}

impl PreferenceStore for AppStore {
    fn load(&self) -> Option<Settings> {
        self.0.load()
    }

    fn save(&self, settings: &Settings) -> Result<(), PreferenceStoreError> {
        self.0
            .save(*settings)
            .map_err(|_refused| PreferenceStoreError)
    }
}

#[uniffi::export]
impl App {
    pub fn preferences(
        &self,
        store: Arc<dyn SettingsStore>,
    ) -> Result<Arc<Preferences>, MobileError> {
        let (signed_in, context) = features::admitted(self, Feature::Preferences)?;
        let machine = Machine::new(
            &context,
            signed_in.session().clone(),
            Arc::new(AppStore(store)),
        )
        .map_err(features::not_admitted)?;
        Ok(Arc::new(Preferences {
            machine,
            build: self.facts().app_version.clone(),
        }))
    }
}

impl Preferences {
    fn act(&self, action: PreferencesAction) -> impl Future<Output = Result<(), MobileError>> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await })
    }
}

#[uniffi::export]
impl Preferences {
    pub fn state(&self) -> PreferencesSnapshot {
        snapshot(&self.machine.state(), &self.build)
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn PreferencesListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        let build = self.build.clone();
        features::watch(
            self.machine.cell().clone(),
            move |state| snapshot(state, &build),
            move |state| listener.changed(state),
        )
        .await
    }

    pub async fn set_theme(&self, theme: ThemeChoice) -> Result<(), MobileError> {
        self.act(PreferencesAction::SetTheme(theme)).await
    }

    pub async fn set_notifications(&self, on: bool) -> Result<(), MobileError> {
        self.act(PreferencesAction::SetNotifications(on)).await
    }

    pub async fn sign_out(&self) -> Result<(), MobileError> {
        self.act(PreferencesAction::SignOut).await
    }
}

fn snapshot(state: &PreferencesState, build: &str) -> PreferencesSnapshot {
    let diagnostics = &state.diagnostics;
    PreferencesSnapshot {
        phase: features::phase(&state.phase),
        settings: state.settings,
        support: SupportFacts {
            build: build.to_owned(),
            core_version: env!("CARGO_PKG_VERSION").to_owned(),
            harness_version: diagnostics.harness_version.clone(),
            instance: diagnostics.instance.clone(),
            admitted: diagnostics
                .admitted
                .iter()
                .copied()
                .filter_map(features::slice)
                .collect(),
        },
        save_failed: state.save_failed,
        signing_out: state.signing_out,
    }
}
