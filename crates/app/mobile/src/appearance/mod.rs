//! The instance's brand and theme as data, so the app draws the instance it
//! is signed in to.
//!
//! Before a manifest is applied the appearance is what discovery said (the
//! display name and sign-in hint), which is presentation only. The branding
//! and theme signed into the manifest replace it once a manifest is applied.
//! Colours, type scale and the icon are compiled into each app from the
//! extension's brand and theme declarations and do not cross here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Mutex, PoisonError};

use systemprompt_device::protocol::manifest::Manifest;
use systemprompt_harness::client::sign_in::{InstanceFacts, MemberPolicySource};
use systemprompt_models::bridge::manifest::{PhoneMemberPolicy, ThemeMode};

/// Where an [`Appearance`] came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AppearanceSource {
    Discovery,
    Manifest,
}

/// The colour scheme the instance asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum InstanceThemeMode {
    System,
    Light,
    Dark,
}

/// The instance's brand and theme as it declares them. Every address is the
/// instance's own; the app fetches and draws them.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Appearance {
    pub source: AppearanceSource,
    pub display_name: Option<String>,
    pub sign_in_hint: Option<String>,
    pub logo_url: Option<String>,
    pub theme_css_url: Option<String>,
    pub docs_url: Option<String>,
    pub contact_email: Option<String>,
    pub theme: Option<String>,
    pub theme_mode: Option<InstanceThemeMode>,
}

impl Appearance {
    fn discovered(facts: &InstanceFacts) -> Self {
        Self {
            source: AppearanceSource::Discovery,
            display_name: facts.display_name.clone(),
            sign_in_hint: facts.sign_in_hint.clone(),
            logo_url: None,
            theme_css_url: None,
            docs_url: None,
            contact_email: None,
            theme: None,
            theme_mode: None,
        }
    }

    fn signed(manifest: &Manifest) -> Self {
        let branding = manifest.branding.clone().unwrap_or_default();
        let settings = manifest.host_settings();
        Self {
            source: AppearanceSource::Manifest,
            display_name: branding.display_name,
            sign_in_hint: branding.sign_in_hint,
            logo_url: branding.logo_url,
            theme_css_url: branding.theme_css_url,
            docs_url: branding.docs_url,
            contact_email: branding.contact_email,
            theme: settings.and_then(|settings| settings.default_theme.clone()),
            theme_mode: settings
                .and_then(|settings| settings.theme_mode)
                .map(InstanceThemeMode::from),
        }
    }
}

impl From<ThemeMode> for InstanceThemeMode {
    fn from(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::System => Self::System,
            ThemeMode::Light => Self::Light,
            ThemeMode::Dark => Self::Dark,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Branding {
    signed: Mutex<Option<Appearance>>,
}

impl Branding {
    pub(crate) fn appearance(&self, facts: &InstanceFacts) -> Appearance {
        self.signed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_else(|| Appearance::discovered(facts))
    }
}

impl MemberPolicySource for Branding {
    fn member_policy(&self, manifest: &Manifest) -> PhoneMemberPolicy {
        *self.signed.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(Appearance::signed(manifest));
        manifest.members.clone().unwrap_or_default()
    }
}
