//! Bridge wire-format models.
//!
//! Types in this module are the on-the-wire shapes shared between the
//! gateway HTTP server (which serves `/v1/bridge/*` endpoints from
//! `crates/entry/api`) and the desktop bridge client (which lives at
//! `bin/bridge` and consumes those endpoints). Keeping a single typed
//! definition here prevents the two sides from drifting — the API
//! handler emits exactly what the bridge deserialises.
//!
//! # Modules
//!
//! - [`manifest`] — the signed manifest envelope and its sub-entries (plugins,
//!   skills, agents, managed MCP servers, user info).
//! - [`cowork_artifact`] — Cowork's native projections of a manifest artifact
//!   (the staged library record and the bundle install manifest).
//! - [`plugin_bundle`] — the `.claude-plugin/plugin.json` manifest shape and
//!   the well-formedness predicate shared by every plugin-bundle
//!   producer/consumer.
//! - [`opencode`] — the `OpenCode` V2 `opencode.json` document and its policy
//!   lockdown, rendered once for the bridge and the headless host.
//! - [`manifest_version`] — the parsed `<rfc3339>-<hex>` version identifier
//!   carried inside every manifest.
//! - [`clients`] — the native apps an instance offers in its discovery document
//!   and the per-platform minimum versions.
//! - [`gateway`] — the whoami, device self-enrolment, session PAT and release
//!   feed bodies.
//! - [`host`] — [`host::HostKind`], the hosts the bridge configures, and
//!   [`host::HostCatalog`], the descriptors of every host a composition serves.
//! - [`instance`] — the public discovery document, instance branding and the
//!   per-instance release window.
//! - [`ids`] — typed newtypes for manifest-scoped identifiers (plugin id,
//!   sha256 digest, signature, tool policy, …) so wire fields carry their
//!   semantics through every layer.
//! - [`person_routes`] — [`person_routes::PersonRoute`], the closed list of
//!   routes a device sends a person's UI session to.
//! - [`profile`] — the `/v1/bridge/profile` payload (gateway base url, auth
//!   scheme, advertised models, per-provider health).
//! - [`update_policy`] — [`update_policy::AutoUpdatePolicy`], the self-update
//!   rule carried in the manifest.
//!
//! Signing, signature verification, and manifest construction
//! (builders) deliberately live in the bridge crate alongside the
//! gateway client — they pull in `ed25519-dalek` and `serde_jcs` which
//! are not appropriate dependencies for this foundation crate.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod catalog;
pub mod clients;
pub mod consumer;
pub mod cowork_artifact;
pub mod envelope;
pub mod gateway;
pub mod governance_decisions;
pub mod heartbeat;
pub mod hook_events;
pub mod host;
pub mod ids;
pub mod instance;
pub mod manifest;
pub mod manifest_version;
pub mod opencode;
pub mod person_routes;
pub mod plugin_bundle;
pub mod profile;
pub mod rollout;
pub mod session;
pub mod update_policy;

pub mod desktop_policy;
