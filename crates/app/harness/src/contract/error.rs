//! Why a member's contributions could not be assembled.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::engine::ExtensionId;
use systemprompt_provider_contracts::{DuplicateDependency, MissingDependency};

/// Why a provide fn did not produce its value.
#[derive(Debug, thiserror::Error)]
pub enum ProvideError {
    #[error(transparent)]
    Missing(#[from] MissingDependency),
    #[error("the provided value could not be built")]
    Failed {
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

/// Why assembly refused the admitted members' contributions.
#[derive(Debug, thiserror::Error)]
pub enum DeviceSlotError {
    #[error("{slot} key {key} contributed by both {first} and {second}")]
    Duplicate {
        slot: &'static str,
        key: String,
        first: ExtensionId,
        second: ExtensionId,
    },
    #[error("extension {owner} could not provide its value")]
    Provide {
        owner: ExtensionId,
        #[source]
        source: ProvideError,
    },
    #[error("extension {owner} requires {type_name}, which nothing provides")]
    Unmet {
        owner: ExtensionId,
        type_name: &'static str,
    },
    #[error("extension {owner} contributed to a slot but is not a resolved member")]
    Unlisted { owner: ExtensionId },
    #[error(transparent)]
    Taken(#[from] DuplicateDependency),
    #[error(transparent)]
    Missing(#[from] MissingDependency),
}
