//! The manifest an instance serves, and the ways it can be made wrong.
//!
//! The payload is core's `SignedManifest`, canonicalised and signed with
//! the instance's Ed25519 key over the exact payload string. It lists the
//! fixture's plugins, each with the digests of the bundle files the
//! instance serves for it; the minimal fixture has none. The harness's model
//! filter names the client families of the fixture's models, as core's
//! gateway writes it. The fixture's host extensions are listed for the
//! harness host in `host_extensions`, as core's gateway lists an instance's.
//!
//! The fixture's phone member policy is signed into the payload as
//! `members`; without one the field is absent. A scripted appearance signs
//! its branding in as `branding`, and its theme as the harness settings of
//! one extra marketplace that carries no plugin.
//!
//! A stale version is dated a day back. It is served after the first manifest
//! of this process, and from the first one when the instance started on a key
//! file an earlier start wrote, so a restart with that fault offers an app
//! that applied the earlier start's manifest an older one.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde_json::json;
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::bridge::manifest::{
    EnvelopeSignature, ManifestSigAlg, ManifestSignature, PhoneMemberPolicy, PluginEntry,
    SignedManifest, SignedManifestEnvelope, key_id_for_pubkey,
};

use crate::plugin::{FixtureError, PluginFixture};
use crate::state::InstanceState;
use crate::token;

const REDATE_AFTER_MINUTES: i64 = 4;
const VERSION_SUFFIX: &str = "5c21b7ed";
const OTHER_USER: &str = "scripted-other-user";
const THEME_MARKETPLACE: &str = "scripted-appearance";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManifestFixture {
    fault: Option<ManifestFault>,
    plugins: Vec<PluginFixture>,
    extensions: Vec<ExtensionId>,
    member_policy: Option<PhoneMemberPolicy>,
}

impl ManifestFixture {
    pub fn minimal() -> Self {
        Self::default()
    }

    pub fn with_fault(mut self, fault: ManifestFault) -> Self {
        self.fault = Some(fault);
        self
    }

    pub fn with_plugin(mut self, plugin: PluginFixture) -> Self {
        self.plugins.retain(|held| held.id != plugin.id);
        self.plugins.push(plugin);
        self
    }

    /// Lists `id` in the manifest's `host_extensions` for the harness host,
    /// so the device's extension policy enables it. A repeated id is listed
    /// once.
    pub fn with_extension(mut self, id: ExtensionId) -> Self {
        if !self.extensions.contains(&id) {
            self.extensions.push(id);
        }
        self
    }

    /// The phone member policy the instance would sign for its apps.
    pub fn with_member_policy(mut self, policy: PhoneMemberPolicy) -> Self {
        self.member_policy = Some(policy);
        self
    }

    pub const fn member_policy(&self) -> Option<&PhoneMemberPolicy> {
        self.member_policy.as_ref()
    }

    pub fn extensions(&self) -> &[ExtensionId] {
        &self.extensions
    }

    pub fn fault(&self) -> Option<ManifestFault> {
        self.fault
    }

    pub fn plugins(&self) -> &[PluginFixture] {
        &self.plugins
    }

    pub(crate) fn plugin_file(&self, plugin: &str, path: &str) -> Option<Vec<u8>> {
        self.plugins
            .iter()
            .find(|held| held.id.as_str() == plugin)?
            .served()
            .ok()?
            .remove(path)
    }
}

impl ManifestFixture {
    pub(crate) fn publication(&self, resource: &str, publication: &str) -> Option<&PluginFixture> {
        self.plugins.iter().find(|held| {
            held.published
                && held.resource_id().as_str() == resource
                && held.publication_id().as_str() == publication
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum ManifestFault {
    StaleVersion,
    FutureNotBefore,
    WrongUser,
    ChangedKey,
    BadSignature,
}

#[derive(Debug)]
pub(crate) struct ServedManifest {
    pub(crate) envelope: SignedManifestEnvelope,
    pub(crate) etag: String,
}

pub(crate) fn key_is_rotated(state: &InstanceState) -> bool {
    state.key_rotated.load(Ordering::SeqCst)
        || (state.manifest.fault() == Some(ManifestFault::ChangedKey)
            && state.manifests_served.load(Ordering::SeqCst) > 0)
}

pub(crate) fn serve(state: &InstanceState) -> Result<ServedManifest, FixtureError> {
    let fault = state.manifest.fault();
    let served_before = state.manifests_served.load(Ordering::SeqCst) > 0 || state.keys.reloaded();
    let dated = dated(state);
    let day = TimeDelta::days(1);

    let versioned = if fault == Some(ManifestFault::StaleVersion) && served_before {
        dated - day
    } else {
        dated
    };
    let not_before = if fault == Some(ManifestFault::FutureNotBefore) {
        dated + day
    } else {
        dated
    };
    let user_id = if fault == Some(ManifestFault::WrongUser) {
        OTHER_USER
    } else {
        state.user.user_id.as_str()
    };
    let version = format!(
        "{}-{VERSION_SUFFIX}",
        versioned.to_rfc3339_opts(SecondsFormat::Secs, true)
    );
    let protocols: Vec<&str> = {
        let mut tags: Vec<&str> = state
            .models
            .iter()
            .map(|model| model.family().as_tag())
            .collect();
        tags.sort_unstable();
        tags.dedup();
        tags
    };

    let plugins: Vec<PluginEntry> = state
        .manifest
        .plugins
        .iter()
        .map(PluginFixture::entry)
        .collect::<Result<_, _>>()?;

    let mut manifest: SignedManifest = serde_json::from_value(json!({
        "manifest_version": version,
        "issued_at": dated,
        "not_before": not_before,
        "user_id": user_id,
        "tenant_id": state.user.tenant_id,
        "user": {
            "id": user_id,
            "name": state.user.display_name,
            "email": state.user.email,
            "display_name": state.user.display_name,
            "roles": state.user.roles,
        },
        "plugins": plugins,
        "managed_mcp_servers": [],
        "revocations": [],
        "enabled_hosts": [systemprompt_identifiers::HostId::new("harness")],
        "host_model_protocols": { "harness": protocols },
    }))?;
    manifest.members.clone_from(&state.manifest.member_policy);
    if let Some(appearance) = &state.appearance {
        manifest.branding = Some(appearance.branding.clone());
    }
    if !state.manifest.extensions.is_empty() {
        manifest.host_extensions.insert(
            systemprompt_identifiers::HostId::new("harness"),
            state.manifest.extensions.clone(),
        );
    }
    let payload = match state
        .appearance
        .as_ref()
        .filter(|appearance| appearance.theme.is_some() || appearance.theme_mode.is_some())
    {
        Some(appearance) => {
            let mut body = serde_json::to_value(&manifest)?;
            if let Some(marketplaces) = body.as_object_mut().and_then(|object| {
                object
                    .entry("marketplaces")
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
            }) {
                marketplaces.push(json!({
                    "id": THEME_MARKETPLACE,
                    "name": THEME_MARKETPLACE,
                    "plugin_ids": [],
                    "harness": {
                        "default_theme": appearance.theme,
                        "theme_mode": appearance.theme_mode,
                    },
                }));
            }
            serde_jcs::to_string(&body)?
        },
        None => serde_jcs::to_string(&manifest)?,
    };

    let rotated =
        fault == Some(ManifestFault::ChangedKey) || state.key_rotated.load(Ordering::SeqCst);
    let key = state.keys.manifest_key(rotated);
    let signature = if fault == Some(ManifestFault::BadSignature) {
        token::sign(key, &format!("{payload} "))
    } else {
        token::sign(key, &payload)
    };
    state.manifests_served.fetch_add(1, Ordering::SeqCst);
    Ok(ServedManifest {
        etag: if rotated {
            format!("\"{version}-rotated\"")
        } else {
            format!("\"{version}\"")
        },
        envelope: SignedManifestEnvelope {
            payload,
            signatures: vec![EnvelopeSignature {
                alg: ManifestSigAlg::Ed25519,
                key_id: key_id_for_pubkey(&token::public_key(key)),
                sig_b64: signature.clone(),
            }],
            signature: ManifestSignature::new(signature),
        },
    })
}

fn dated(state: &InstanceState) -> DateTime<Utc> {
    let mut dated = state
        .manifest_dated
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let now = Utc::now();
    if now.signed_duration_since(*dated) > TimeDelta::minutes(REDATE_AFTER_MINUTES) {
        *dated = now;
    }
    *dated
}
