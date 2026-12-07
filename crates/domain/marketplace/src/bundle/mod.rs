//! Build-from-spec plugin bundle assembler.
//!
//! [`build_plugin_bundle`] turns a [`PluginConfig`] spec plus the instance's
//! already-resolved catalogue ([`BundleContent`]) into the canonical
//! installable bundle: a `.claude-plugin/plugin.json` manifest rooted over
//! `skills/<n>/SKILL.md`, `rules/<n>.md`, `agents/<n>.md`,
//! `artifacts/{manifest.json,<id>.html,<id>.json}`, `.mcp.json`,
//! `rules/<id>.md`, and plugin-local scripts. It is the single owner of the
//! bundle contract — the gateway serve
//! path (manifest hashes *and* byte streaming), the CLI generator, and the
//! marketplace export all consume it rather than re-implementing the layout.
//!
//! ## Determinism
//!
//! The assembler is a pure function of the spec and the on-disk content: the
//! returned [`PluginBundle`] is keyed by sorted bundle-relative path and the
//! manifest's content-version hash is computed over every other file. Two calls
//! over identical inputs therefore produce byte-identical bundles, so the
//! manifest layer and the byte-serving layer agree without coordination.
//!
//! ## Boundary
//!
//! Platform-specific concerns (auth'd hook injection, per-skill tracking
//! tokens, download packaging) live with the *consumer*, never here. The
//! assembler only emits the host-facing contract.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use sha2::{Digest, Sha256};
use systemprompt_identifiers::{PluginId, SkillId};
use systemprompt_manifest::services::PluginConfig;
use systemprompt_models::bridge::manifest::{
    AgentEntry, ArtifactEntry, ManagedMcpServer, RuleEntry, SkillEntry,
};
use systemprompt_models::bridge::plugin_bundle::{
    ManifestAuthor, ManifestDependency, PLUGIN_MANIFEST_RELPATH, PluginManifest,
    bundle_has_manifest,
};
pub use systemprompt_models::bridge::plugin_bundle::{
    NODE_LOCKFILES, NODE_PACKAGE_FILE, node_lockfile,
};

use crate::error::MarketplaceError;
use crate::managed::RevisionFiles;
use plugin_source::PluginSource;

mod agents;
mod artifacts;
mod mcp;
mod plugin_source;
mod rules;
mod skills;

pub(crate) use agents::resolve_agents;
pub(crate) use rules::resolve_rule_ids;
pub(crate) use skills::resolve_skill_ids;

#[derive(Debug, Clone)]
pub struct BundleFile {
    pub bytes: Vec<u8>,
    pub executable: bool,
}

pub type PluginBundle = BTreeMap<String, BundleFile>;

// Why: the plugin archive the bridge downloads: one tar entry per bundle path,
// mode `0755` for executables.
pub fn pack_plugin_bundle(bundle: &PluginBundle) -> systemprompt_loader::BundleResult<Vec<u8>> {
    systemprompt_loader::bundle::pack::create_tarball_from_memory(
        bundle
            .iter()
            .map(|(path, file)| (path.as_str(), file.bytes.as_slice(), file.executable)),
    )
}

#[derive(Debug)]
pub struct BundleContent<'a> {
    pub skills: &'a [SkillEntry],
    pub rules: &'a [RuleEntry],
    pub agents: &'a [AgentEntry],
    pub mcp_servers: &'a [ManagedMcpServer],
    pub disabled_mcp_servers: &'a BTreeSet<String>,
    pub artifacts: &'a [ArtifactEntry],
    pub plugins_root: &'a Path,
    pub managed_files: &'a BTreeMap<SkillId, RevisionFiles>,
    pub managed_plugin_files: &'a BTreeMap<PluginId, RevisionFiles>,
}

const HOOKS_RELPATH: &str = "./hooks/hooks.json";

pub fn build_plugin_bundle(
    config: &PluginConfig,
    content: &BundleContent<'_>,
) -> Result<PluginBundle, MarketplaceError> {
    let mut bundle = PluginBundle::new();

    let agent_ids = resolve_agents(config, content.agents);
    skills::append_skill_files(config, content, &agent_ids, &mut bundle)?;
    rules::append_rule_files(config, content, &mut bundle);
    agents::append_agent_files(config, content, &agent_ids, &mut bundle);
    artifacts::append_artifact_files(config, content, &mut bundle)?;
    mcp::append_mcp_file(
        config,
        content.mcp_servers,
        content.disabled_mcp_servers,
        &mut bundle,
    )?;
    let source = content.managed_plugin_files.get(&config.id).map_or_else(
        || PluginSource::Disk(content.plugins_root.join(config.id.as_str())),
        PluginSource::Managed,
    );
    append_script_files(config, &source, &mut bundle)?;
    append_package_files(&source, &mut bundle)?;
    append_host_files(&source, &mut bundle)?;

    let version = content_version(&config.version, &bundle);
    let manifest = build_manifest(config, &version);
    let json = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| MarketplaceError::catalog("serialise plugin manifest", e))?;
    bundle.insert(
        PLUGIN_MANIFEST_RELPATH.to_owned(),
        BundleFile {
            bytes: json,
            executable: false,
        },
    );

    debug_assert!(bundle_has_manifest(bundle.keys().map(String::as_str)));
    Ok(bundle)
}

#[must_use]
pub fn bundle_has_content(bundle: &PluginBundle) -> bool {
    bundle.keys().any(|path| path != PLUGIN_MANIFEST_RELPATH)
}

fn build_manifest(config: &PluginConfig, version: &str) -> PluginManifest {
    PluginManifest {
        name: config.id.as_str().to_owned(),
        description: config.description.clone(),
        version: version.to_owned(),
        author: Some(ManifestAuthor {
            name: config.author.name.clone(),
            email: config.author.email.clone(),
        }),
        hooks: Some(HOOKS_RELPATH.to_owned()),
        keywords: config.keywords.clone(),
        installation_preference: None,
        dependencies: config
            .dependencies
            .iter()
            .map(ManifestDependency::from)
            .collect(),
        ..PluginManifest::default()
    }
}

fn append_package_files(
    source: &PluginSource<'_>,
    bundle: &mut PluginBundle,
) -> Result<(), MarketplaceError> {
    let Some(package) = source.read(NODE_PACKAGE_FILE)? else {
        return Ok(());
    };
    let mut lock = None;
    for name in NODE_LOCKFILES {
        if let Some(bytes) = source.read(name)? {
            lock = Some((name, bytes));
            break;
        }
    }
    let Some((lockfile, lock_bytes)) = lock else {
        return Ok(());
    };
    for (name, bytes) in [(NODE_PACKAGE_FILE, package), (lockfile, lock_bytes)] {
        bundle.insert(
            name.to_owned(),
            BundleFile {
                bytes,
                executable: false,
            },
        );
    }
    Ok(())
}

// Why: `hosts/<host>/…` is host-native content (an OpenCode plugin module, a
// theme) that the bridge projects verbatim, so it travels with the bundle.
fn append_host_files(
    source: &PluginSource<'_>,
    bundle: &mut PluginBundle,
) -> Result<(), MarketplaceError> {
    for (path, bytes) in source.under("hosts")? {
        let executable = source.executable(&path);
        bundle.insert(path, BundleFile { bytes, executable });
    }
    Ok(())
}

fn content_version(base: &str, bundle: &PluginBundle) -> String {
    let mut hasher = Sha256::new();
    for (path, file) in bundle {
        hasher.update(path.as_bytes());
        hasher.update(b"\0");
        hasher.update(&file.bytes);
        hasher.update(b"\0");
    }
    let digest = hasher.finalize();
    format!("{base}+{}", hex::encode(&digest[..4]))
}

fn append_script_files(
    config: &PluginConfig,
    source: &PluginSource<'_>,
    bundle: &mut PluginBundle,
) -> Result<(), MarketplaceError> {
    for script in &config.scripts {
        if script.source == "generated:tracking" {
            continue;
        }
        let Some(bytes) = source.read(&script.source)? else {
            continue;
        };
        bundle.insert(
            format!("scripts/{}", script.name),
            BundleFile {
                bytes,
                executable: true,
            },
        );
    }
    Ok(())
}
