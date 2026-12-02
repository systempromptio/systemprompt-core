//! Unified authorization decision plane.
//!
//! Houses the deny-overrides resolver, `access_control_rules` repository,
//! and [`AuthzDecisionHook`] extension surface shared by the gateway
//! `/v1/messages` proxy and the MCP RBAC middleware. Both call
//! [`resolve`][resolver::resolve] with different `entity_type` / `entity_id`
//! pairs against the same table and audit shape.
//!
//! # Three-layer model
//!
//! Authorization runs in three layers, in order. Each can only tighten an
//! earlier `Allow`; none can loosen a `Deny`.
//!
//! 1. **PBAC** — `Permission` enum on the JWT `scope` claim, enforced at the
//!    route boundary by `with_auth(scope)`. Lives in core. Always on.
//! 2. **RBAC** — `access_control_rules` table evaluated by
//!    [`resolve`][resolver::resolve] (and the [`RuleBasedHook`] that wraps it)
//!    against `AuthzRequest.{user_id, roles}`. Lives in core. Always on after
//!    PBAC; empty table = allow-all at this layer.
//! 3. **ABAC hook** — [`AuthzDecisionHook::evaluate`] called after RBAC. Lives
//!    in extensions; core ships [`RuleBasedHook`], [`DenyAllHook`],
//!    [`AllowAllHook`], [`WebhookHook`], and the [`CompositeAuthzHook`]
//!    composer for the multi-extension case. Extensions read
//!    `AuthzRequest.attributes` (the opaque tenant-defined bag) and pattern on
//!    `AuthzContext.kind` for enforcement-site dispatch.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod audit;
pub mod composite;
pub mod error;
pub mod extension;
pub mod gateway_entities;
pub mod hook;
pub mod ingestion;
pub mod keep;
pub mod late_hook;
pub mod marketplace_floor;
pub mod parent_chain;
pub mod plane;
pub mod reconcile;
pub mod registry;
pub mod repository;
pub mod resolver;
pub mod rule_based;
mod rule_based_cache;
pub mod rules_file;
pub mod runtime;
pub mod scope_binding;
pub mod subject;
pub mod subject_cell;
pub mod subject_directory;
pub mod traffic;
pub mod types;

pub use audit::{
    AUDIT_WRITE_FAILED_TOTAL, AuthzAuditSink, AuthzSource, DbAuditSink, DecisionAggregate,
    DecisionAnalyticsRepository, DecisionDimension, DecisionFilter, DecisionReferenceSuggestion,
    DecisionRow, DecisionSeriesPoint, GovernanceDecisionRecord, GovernanceDecisionRepository,
    GovernanceWarningRow, NullAuditSink, UserGovernanceDecisionRow, insert_governance_decision,
    list_governance_warnings, list_trace_ids_with_decision, list_user_governance_decisions,
};
pub use composite::CompositeAuthzHook;
pub use error::{AuthzBootstrapError, AuthzError, AuthzResult};
pub use extension::AuthzExtension;
pub use gateway_entities::{GatewayReconcileReport, reconcile_gateway_entities_exact};
pub use hook::{AllowAllHook, AuthzDecisionHook, DenyAllHook, SharedAuthzHook, WebhookHook};
pub use ingestion::{
    AccessControlIngestionService, CONSOLE_SOURCE_PREFIX, IngestOptions, IngestReport, IngestScope,
    RegisteredEntities, SERVICES_SOURCE, UnknownSubject,
};
pub use keep::{BulkKeepQuery, allowed_ids};
pub use late_hook::{AuthzHookBinder, AuthzHookCell, LateAuthzHook};
pub use marketplace_floor::member_attribute_floor;
pub use parent_chain::{
    ChainIndexCache, ChainSources, DecisionFacts, LoadedParent, MarketplaceSource,
    ParentChainIndex, ResolveBase,
};
pub use plane::{ACCESS_CONTROL_PLANE, AccessControlPlane, render_current_rules};
pub use reconcile::{ReconcileReport, reconcile_composed_bundles, reconcile_services_authz};
pub use registry::AuthzWiring;
pub use repository::{
    AccessControlRepository, ChainFingerprint, EntityChanges, EntityChangesOutcome,
    EntityRetirement, EntityUpsert, RuleCorrection, RuleUpsert, UpsertRuleParams,
};
pub use rule_based::RuleBasedHook;
pub use runtime::build_authz_hook;
pub use scope_binding::ScopeBindingError;
pub use subject::{
    NO_SUBJECT_ATTRIBUTES, RESERVED_SUBJECT_DIMENSIONS, ROLE_PRECEDENCE,
    SharedSubjectAttributeProvider, SubjectAttributeError, SubjectAttributeProvider,
    SubjectAttributeSource, SubjectAttributes, SubjectDimension, SubjectProviderEntry,
    SubjectProviderError, SubjectProviderSet, SubjectSourceError, USER_PRECEDENCE,
    default_attribution_value, dimensions_of, gather_subject_attributes,
};
pub use subject_cell::SubjectSourceCell;
pub use subject_directory::{RoleDirectory, SharedRoleDirectory};
pub use traffic::{TRAFFIC_PRECEDENCE, TrafficProvider};
pub use types::{
    Access, AccessRule, AuthzContext, AuthzDecision, AuthzRequest, Decision, DecisionTag,
    DenyReason, EntityKind, EntityRef, EntityRow, MatchedBy, PendingReason, RuleGrant, RuleRecord,
    RuleType, RuleTypeError, SubjectRef,
};
