//! The conferral vocabulary: the name of a sealed conferral row, the row
//! itself, the kernel's own rows and the closed table of install conferrals.
//!
//! A conferral lets the route state, and the commands, of exactly one named
//! core member read a value another core member provided sealed, or a sealed
//! host seed (the provider is then [`KERNEL_OWNER`]). Each [`SealedConferral`]
//! names the row, the provider's id and the holder's id; nothing else carries
//! a sealed member value across a member boundary at runtime. The rows a
//! member provides or holds are written by the composition and handed to the
//! kernel in the admission handoff's [`Reservations`](super::Reservations);
//! the kernel's own rows are named here. A host seed's row is recorded by the
//! host that seeds it (`Dependencies::with_sealed_conferred`), with the
//! holder the handed table names. A provider declares a provide under a row
//! name with `Contributions::provide_conferred`; the composition and the
//! kernel refuse the provide unless the provider has core standing and is the
//! row's provider, and every read through a route set's or command's
//! resolution re-checks the row against the reading owner and its standing
//! (`Reservations::conferral_admits`), so a forged row, a forged provider or
//! an install holder reads nothing. The row the kernel itself holds
//! ([`HELD_CALL_LEDGER_ROW`]) names a member value only the kernel's MCP
//! proxy reads, which checks the row: no member's route state or command reads
//! it. The same ledger reaches the document routes as its own type under its
//! own row, so each holder reads only its own value. The services-refresh row
//! ([`SERVICES_REFRESH_ROW`]) is host-seeded: the kernel seals one operation
//! that refreshes the services bundle and reports its status, and confers it
//! on the row's holder; the operation's holder reads neither the boot profile,
//! its secrets nor the cache epochs the operation runs over. The two proxy
//! rows ([`AGENT_PROXY_ROW`], [`MCP_PROXY_ROW`]) are host-seeded the same way:
//! each confers a late-bound handle to the kernel's proxy engine, which the
//! API binds when it builds its routes.
//!
//! The second table, [`INSTALL_CONFERRALS`], names the capabilities core
//! confers on any admitted member, install standing included, that declared
//! the row (`Contributions::conferral`, `Contributions::token_audience`). The
//! kernel issues four of them itself ([`InstallConferral::kernel_issued`]);
//! the composition names the core provider of each other row
//! ([`InstallProvider`]). The issuer is sealed, no member reads it, and the
//! kernel refuses any other member's provide of its type. A member reads only
//! its own handle, through its provide fns, factories and slot builds
//! (`Resolved::member_cipher`, `Resolved::share_tokens`,
//! `Resolved::git_source_sync`, `Resolved::token_minter`,
//! `Resolved::broker_calls`, `Resolved::admitted_models`,
//! `Resolved::agent_invoker`, `Resolved::document_grants`,
//! `Resolved::document_folder_ids`); a command's or a
//! route set's resolution reads none, and an undeclared row, an absent issuer
//! or an issuer from another provider is the `MissingDependency` of the
//! handle type, so the provide fails typed and boot names the grant.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::any::{TypeId, type_name};

use systemprompt_models::auth::ScopedTokenMinter;
use systemprompt_models::document_folder_ids::DocumentFolderIds;
use systemprompt_models::document_grants::DocumentGrants;
use systemprompt_traits::{
    AdmittedModels, AgentInvoker, BrokerCallVerifier, DynConferralIssuer, GitSourceSync,
    MemberCipher, ShareTokenSigner,
};

use crate::router::ProvidedValue;

/// The name of a sealed conferral row.
///
/// A provider declares its provide under it and the composition's table
/// gives it a provider and a holder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConferralName(&'static str);

impl ConferralName {
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

pub const HELD_CALL_LEDGER_ROW: ConferralName = ConferralName::new("held-call-ledger");
pub const SIGNING_KEYS_ROW: ConferralName = ConferralName::new("identity-signing-keys");
pub const TOKEN_AUTHORITY_ROW: ConferralName = ConferralName::new("identity-token-authority");
pub const OWNER_REASSIGNMENTS_ROW: ConferralName =
    ConferralName::new("identity-owner-reassignments");
pub const SERVICES_REFRESH_ROW: ConferralName = ConferralName::new("services-refresh");
pub const AGENT_PROXY_ROW: ConferralName = ConferralName::new("agent-proxy-engine");
pub const MCP_PROXY_ROW: ConferralName = ConferralName::new("mcp-proxy-engine");

/// One sealed value its provider confers on one holder, both named by
/// extension id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SealedConferral {
    pub row: &'static str,
    pub provider: &'static str,
    pub holder: &'static str,
}

impl SealedConferral {
    #[must_use]
    pub const fn new(row: ConferralName, provider: &'static str, holder: &'static str) -> Self {
        Self {
            row: row.as_str(),
            provider,
            holder,
        }
    }
}

/// The sealed conferral row the composition binds a provided-value mount
/// condition to: the set is mounted only while that row's value is provided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConditionRow {
    pub value: ProvidedValue,
    pub row: &'static str,
}

impl ConditionRow {
    #[must_use]
    pub const fn new(value: ProvidedValue, row: ConferralName) -> Self {
        Self {
            value,
            row: row.as_str(),
        }
    }
}

/// The core provider the composition names for one install conferral the
/// kernel does not issue itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallProvider {
    pub row: InstallConferral,
    pub provider: &'static str,
}

/// One capability of [`INSTALL_CONFERRALS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstallConferral {
    MemberCipher,
    ShareTokens,
    GitSourceSync,
    ScopedTokens,
    BrokerCalls,
    AdmittedModels,
    AgentInvocations,
    DocumentGrants,
    DocumentFolderIds,
}

pub const INSTALL_CONFERRALS: &[InstallConferral] = &[
    InstallConferral::MemberCipher,
    InstallConferral::ShareTokens,
    InstallConferral::GitSourceSync,
    InstallConferral::ScopedTokens,
    InstallConferral::BrokerCalls,
    InstallConferral::AdmittedModels,
    InstallConferral::AgentInvocations,
    InstallConferral::DocumentGrants,
    InstallConferral::DocumentFolderIds,
];

impl InstallConferral {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::MemberCipher => "member-cipher",
            Self::ShareTokens => "share-tokens",
            Self::GitSourceSync => "git-source-sync",
            Self::ScopedTokens => "scoped-tokens",
            Self::BrokerCalls => "broker-calls",
            Self::AdmittedModels => "admitted-models",
            Self::AgentInvocations => "agent-invocations",
            Self::DocumentGrants => "document-grants",
            Self::DocumentFolderIds => "document-folder-ids",
        }
    }

    #[must_use]
    pub const fn kernel_issued(self) -> bool {
        matches!(
            self,
            Self::MemberCipher | Self::ShareTokens | Self::ScopedTokens | Self::BrokerCalls
        )
    }

    /// Whether a child host (a process serving MCP or an agent) issues the
    /// row as the API does.
    ///
    /// A child host holds no token authority, no encryption master key and no
    /// agent runtime, so every row that needs one of them is withheld there.
    /// `document-grants` needs none: its issuer runs the document store's own
    /// sharing rules as the calling user, and a child host that seeds the
    /// document store already serves that store's sharing tools to the same
    /// caller, so a member's handle there reaches nothing the caller's own
    /// call could not.
    #[must_use]
    pub const fn child_host_issued(self) -> bool {
        matches!(self, Self::DocumentGrants)
    }

    #[must_use]
    pub const fn issuer_type_id(self) -> TypeId {
        match self {
            Self::MemberCipher => TypeId::of::<DynConferralIssuer<dyn MemberCipher>>(),
            Self::ShareTokens => TypeId::of::<DynConferralIssuer<dyn ShareTokenSigner>>(),
            Self::GitSourceSync => TypeId::of::<DynConferralIssuer<dyn GitSourceSync>>(),
            Self::ScopedTokens => TypeId::of::<DynConferralIssuer<dyn ScopedTokenMinter>>(),
            Self::BrokerCalls => TypeId::of::<DynConferralIssuer<dyn BrokerCallVerifier>>(),
            Self::AdmittedModels => TypeId::of::<DynConferralIssuer<dyn AdmittedModels>>(),
            Self::AgentInvocations => TypeId::of::<DynConferralIssuer<dyn AgentInvoker>>(),
            Self::DocumentGrants => TypeId::of::<DynConferralIssuer<dyn DocumentGrants>>(),
            Self::DocumentFolderIds => TypeId::of::<DynConferralIssuer<dyn DocumentFolderIds>>(),
        }
    }

    #[must_use]
    pub fn issuer_type_name(self) -> &'static str {
        match self {
            Self::MemberCipher => type_name::<DynConferralIssuer<dyn MemberCipher>>(),
            Self::ShareTokens => type_name::<DynConferralIssuer<dyn ShareTokenSigner>>(),
            Self::GitSourceSync => type_name::<DynConferralIssuer<dyn GitSourceSync>>(),
            Self::ScopedTokens => type_name::<DynConferralIssuer<dyn ScopedTokenMinter>>(),
            Self::BrokerCalls => type_name::<DynConferralIssuer<dyn BrokerCallVerifier>>(),
            Self::AdmittedModels => type_name::<DynConferralIssuer<dyn AdmittedModels>>(),
            Self::AgentInvocations => type_name::<DynConferralIssuer<dyn AgentInvoker>>(),
            Self::DocumentGrants => type_name::<DynConferralIssuer<dyn DocumentGrants>>(),
            Self::DocumentFolderIds => type_name::<DynConferralIssuer<dyn DocumentFolderIds>>(),
        }
    }
}
