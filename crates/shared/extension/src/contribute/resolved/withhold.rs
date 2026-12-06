//! Which provider a value was provided by, which provider a sealed value's
//! reader is checked against, and whether an install-scoped resolution
//! withholds it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::any::TypeId;

use systemprompt_identifiers::ExtensionId;
use systemprompt_provider_contracts::DependencyProvider;

use crate::reserved::{KERNEL_OWNER, install_reads};

impl super::Resolved<'_> {
    pub(crate) fn provider_id_of<T: Send + Sync + 'static>(&self) -> Option<&str> {
        provider_id(self.state.provider_of::<T>())
    }
}

pub(super) fn provider_id(provider: Option<&DependencyProvider>) -> Option<&str> {
    match provider {
        Some(DependencyProvider::Extension(provider)) => Some(provider.as_str()),
        Some(DependencyProvider::Host) => Some(KERNEL_OWNER),
        None => None,
    }
}

pub(super) fn install_withholds<T: Send + Sync + 'static>(
    provider: Option<&DependencyProvider>,
    owner: &ExtensionId,
) -> bool {
    match provider {
        Some(DependencyProvider::Extension(provider)) => provider != owner,
        _ => !install_reads(TypeId::of::<T>()),
    }
}
