//! The errors a contribution, a provide fn, a factory and a slot build can
//! return.
//!
//! A [`ContributionError`] is raised while a member declares: the builder
//! methods only store, so a malformed route path or base is recorded on the
//! value and surfaced once, when the composition reads the member's sink.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ExtensionId;
use systemprompt_provider_contracts::MissingDependency;
use systemprompt_traits::BoxedSource;

use crate::authz::HandlerVerifier;
use crate::error::ExtensionConfigError;

#[derive(Debug, thiserror::Error)]
pub enum ContributionError {
    #[error("invalid route path {0}")]
    InvalidPath(&'static str),
    #[error("invalid extension base {0}")]
    InvalidBase(&'static str),
    #[error("route set at {0:?} declared through the wrong builder")]
    RouteSetKind(crate::router::BaseRef),
    #[error("unsupported method {0}")]
    UnsupportedMethod(http::Method),
    #[error("a route declares the {0:?} body limit, which its set does not register")]
    UnregisteredBodyLimit(crate::router::NamedBodyLimit),
    #[error("a step-up is selected before any route of its set is declared")]
    StepUpWithoutRoute,
    #[error("a token gate of the {gate:?} verifier names a mark sealed to {mark:?}")]
    TokenMarkVerifier {
        mark: HandlerVerifier,
        gate: HandlerVerifier,
    },
    #[error("schema {0} declared twice")]
    DuplicateSchema(&'static str),
    #[error("config section invalid")]
    Config(#[from] ExtensionConfigError),
    #[error("declared secret prefix invalid")]
    SecretPattern {
        #[source]
        source: systemprompt_traits::SecretPatternError,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum ProvideError {
    #[error(transparent)]
    Missing(MissingDependency),
    #[error("provider failed")]
    Failed(#[source] BoxedSource),
    #[error("the value is withheld on this host")]
    Withheld,
}

impl From<MissingDependency> for ProvideError {
    fn from(missing: MissingDependency) -> Self {
        if missing.is_withheld() {
            Self::Withheld
        } else {
            Self::Missing(missing)
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FactoryError {
    #[error(transparent)]
    Missing(#[from] MissingDependency),
    #[error("factory failed")]
    Failed(#[source] BoxedSource),
}

impl FactoryError {
    #[must_use]
    pub fn into_slot_error(self, slot: &'static str, owner: &ExtensionId) -> SlotError {
        match self {
            Self::Missing(missing) => SlotError::Missing(missing),
            Self::Failed(source) => SlotError::Entry {
                slot,
                owner: owner.clone(),
                source,
            },
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SlotError {
    #[error("outbound tag {tag} shadows a built-in adapter")]
    OutboundShadowsBuiltin { tag: String, owner: ExtensionId },
    #[error("{slot}: tag {tag} declared twice")]
    DuplicateTag { slot: &'static str, tag: String },
    #[error("{slot}: id {id} declared twice")]
    DuplicateId { slot: &'static str, id: String },
    #[error("{slot} is single-valued; {count} entries")]
    MultipleEntries { slot: &'static str, count: usize },
    #[error("{slot}: {owner}")]
    Entry {
        slot: &'static str,
        owner: ExtensionId,
        #[source]
        source: BoxedSource,
    },
    #[error("{slot} refused")]
    Refused {
        slot: &'static str,
        #[source]
        source: BoxedSource,
    },
    #[error("{owner}: audience resolver {resolver} claims reserved subject {subject}")]
    ReservedAudience {
        owner: ExtensionId,
        resolver: &'static str,
        subject: String,
    },
    #[error(
        "audience dimension {dimension} is claimed by {first_owner} ({first}) and \
         {second_owner} ({second})"
    )]
    SharedAudienceDimension {
        dimension: String,
        first_owner: ExtensionId,
        first: &'static str,
        second_owner: ExtensionId,
        second: &'static str,
    },
    #[error(
        "{owner} is not a core member; only a core member contributes a resource visibility seam"
    )]
    InstallVisibility { owner: ExtensionId },
    #[error("subject kind {kind} is answered by {first} and {second}")]
    SharedVisibilityKind {
        kind: &'static str,
        first: ExtensionId,
        second: ExtensionId,
    },
    #[error("{owner}'s visibility seam answers kinds other than the {declared:?} it declared")]
    UndeclaredVisibilityKinds {
        owner: ExtensionId,
        declared: &'static [&'static str],
    },
    #[error(transparent)]
    Missing(#[from] MissingDependency),
}
