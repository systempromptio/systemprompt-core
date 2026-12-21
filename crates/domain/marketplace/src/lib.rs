//! # systemprompt-marketplace
//!
//! The marketplace bounded context: resolving which marketplaces are enabled,
//! loading the on-disk catalogue, scoping and per-user filtering it, and
//! assembling the canonical signed bridge manifest. The manifest is the union
//! of every enabled marketplace; who may see each entry is decided by the
//! authz cascade, one parent chain per owning marketplace.
//!
//! ## Public surface
//!
//! - [`MarketplaceService`]: read-only resolution over a borrowed
//!   `ServicesConfig` (lookup, the enabled set, the rendering default,
//!   referential-integrity check).
//! - [`catalog`]: on-disk loaders projecting the services tree into the signed
//!   `*Entry` records the manifest carries. [`CatalogContent`] owns the
//!   resolved catalogue; [`plugin_bundles`] is the single source of the scoped,
//!   content-gated plugin bundles shared by the manifest and serving paths.
//! - [`bundle`]: the build-from-spec plugin-bundle assembler
//!   ([`build_plugin_bundle`]) — the single owner of the `.claude-plugin`
//!   bundle contract, consumed by both the manifest and byte-serving paths.
//! - [`scope_to_union`] / [`union_include`] / [`enabled_marketplaces`]:
//!   marketplace scoping of the catalogue lists across every enabled
//!   marketplace.
//! - [`MarketplaceMembership`]: which enabled marketplaces own each entry,
//!   carried on the candidate and turned into authz parent chains.
//! - [`ManifestService`]: assemble a scoped, filtered [`MarketplaceCandidate`]
//!   and seal the manifest into its signed envelope.
//! - [`MarketplaceFilter`] / [`MarketplaceCandidate`] / [`AllowAllFilter`]: the
//!   per-user filtering contract applied before signing.
//! - [`render_marketplace_json`] / [`render_marketplace_list`]: JSON
//!   projections for the HTTP catalogue endpoints.
//! - [`MarketplaceFilterRegistration`] / [`discover_filters`]: the inventory
//!   slot and lookup used to wire an extension-supplied filter.
//! - [`import`]: [`import_anthropic_tree`] translates a repository authored in
//!   Anthropic `.claude-plugin` form into the services tree the loader reads,
//!   taking everything that format cannot express from strict sidecars.
//! - [`DevFileFilter`]: the dev-only files (skill `README.md`, tests, fixtures,
//!   the kit's `.systempromptignore`) kept out of the client tree.
//!
//! ## Error model
//!
//! [`MarketplaceError`] is the crate-wide error for fallible services
//! (lookup, catalogue load, signing); [`MarketplaceFilterError`] is the
//! narrower error a filter implementation returns and folds into it.
//!
//! ## Layer
//!
//! Domain crate. Depends on `systemprompt-models` (wire types),
//! `systemprompt-identifiers` (typed IDs), `systemprompt-database` (the
//! `DbPool` handle passed to filter factories), and `systemprompt-security`
//! (manifest signing). Managed resources use owner-scoped database
//! repositories. Disk loaders take a
//! services-root path, never an `AppContext`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#![forbid(unsafe_code)]
#[doc(hidden)]
pub use ::inventory as __inventory;

pub mod bundle;
mod candidate;
pub mod catalog;
pub mod dev_files;
mod error;
mod extension;
mod filter;
pub mod import;
pub mod inventory;
mod keep;
pub mod managed;
mod manifest;
mod membership;
mod registry;
mod scope;
mod service;
pub mod trace;
mod view;

pub use bundle::{
    BundleContent, BundleFile, PluginBundle, build_plugin_bundle, bundle_has_content,
    skill_bundle_markdown, skill_bundle_path,
};
pub use candidate::{EntryKeepSets, FilterContext, ManifestEntries, MarketplaceCandidate};
pub use catalog::{
    BundleMap, CatalogContent, MarketplaceCache, RESOLVED_CAPACITY, RESOLVED_TTL, ResolvedCatalog,
    ResolvedKey, plugin_bundles,
};
pub use dev_files::{DevFileError, DevFileFilter, IGNORE_FILE};
pub use error::{MarketplaceError, MarketplaceFilterError};
pub use extension::ManagedResourcesExtension;
pub use filter::{AllowAllFilter, MarketplaceFilter};
pub use import::{
    ImportOptions, ImportReport, ImportWarning, import_anthropic_tree, import_anthropic_tree_with,
};
pub use keep::{KeepSetsSubject, keep_sets};
pub use managed::{ManagedRepository, ManagedResourceResolver, ManagedSkillResolution};
pub use manifest::{AssembleRequest, ManifestService};
pub use membership::MarketplaceMembership;
pub use registry::{MarketplaceFactoryContext, MarketplaceFilterRegistration, discover_filters};
pub use scope::{enabled_marketplaces, scope_to_marketplace, scope_to_union, union_include};
pub use service::MarketplaceService;
pub use trace::{ManifestTrace, NoopTrace, TraceEvent, TraceKind, TraceSink, TraceStage};
pub use view::{render_marketplace_json, render_marketplace_list};
