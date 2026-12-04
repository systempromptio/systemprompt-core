//! Preferences: the user's own settings on this device (appearance and
//! whether notifications are wanted), the diagnostics a support request
//! carries, and sign-out.
//!
//! Settings are kept through a [`PreferenceStore`] the binding layer
//! supplies; nothing here is sent to the instance except sign-out.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_identifiers::PhoneFeatureId;

use crate::client::core::{ClientContext, NotAdmitted, Phase, StateCell, features};
use crate::client::session::{Session, SessionAction};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub notifications: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            notifications: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the preference store could not be written")]
pub struct PreferenceStoreError;

/// Where this device keeps the user's settings.
pub trait PreferenceStore: Send + Sync + fmt::Debug {
    fn load(&self) -> Option<Settings>;
    fn save(&self, settings: &Settings) -> Result<(), PreferenceStoreError>;
}

/// What a support request carries: versions and the instance, no secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostics {
    pub harness_version: String,
    pub instance: String,
    pub admitted: Vec<PhoneFeatureId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferencesState {
    pub phase: Phase,
    pub settings: Settings,
    pub diagnostics: Diagnostics,
    pub save_failed: bool,
    pub signing_out: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferencesAction {
    SetTheme(ThemeChoice),
    SetNotifications(bool),
    SignOut,
}

#[derive(Debug, Clone)]
pub struct Preferences {
    cell: StateCell<PreferencesState>,
    store: Arc<dyn PreferenceStore>,
    session: Session,
}

impl Preferences {
    pub fn new(
        context: &ClientContext,
        session: Session,
        store: Arc<dyn PreferenceStore>,
    ) -> Result<Self, NotAdmitted> {
        context.require(&PhoneFeatureId::new(features::PREFERENCES))?;
        let settings = store.load().unwrap_or_default();
        Ok(Self {
            cell: StateCell::new(PreferencesState {
                phase: Phase::Content,
                settings,
                diagnostics: Diagnostics {
                    harness_version: env!("CARGO_PKG_VERSION").to_owned(),
                    instance: session.state().instance.address,
                    admitted: context.admission().features(),
                },
                save_failed: false,
                signing_out: false,
            }),
            store,
            session,
        })
    }

    #[must_use]
    pub fn state(&self) -> PreferencesState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<PreferencesState> {
        &self.cell
    }

    pub async fn act(&self, action: PreferencesAction) {
        match action {
            PreferencesAction::SetTheme(theme) => self.change(|settings| settings.theme = theme),
            PreferencesAction::SetNotifications(on) => {
                self.change(|settings| settings.notifications = on);
            },
            PreferencesAction::SignOut => {
                self.cell.update(|state| {
                    state.signing_out = true;
                    state.phase = Phase::Waiting;
                });
                self.session.act(SessionAction::SignOut).await;
                self.cell.update(|state| {
                    state.signing_out = false;
                    state.phase = Phase::Content;
                });
            },
        }
    }

    fn change(&self, edit: impl FnOnce(&mut Settings)) {
        let mut settings = self.state().settings;
        edit(&mut settings);
        let saved = self.store.save(&settings).is_ok();
        self.cell.update(|state| {
            if saved {
                state.settings = settings;
            }
            state.save_failed = !saved;
        });
    }
}
