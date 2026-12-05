//! Where a notification, a link or a feed row opens: core's own read models
//! and the destinations members declare.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;
use std::sync::Arc;

use systemprompt_identifiers::engine::{CallId, DestinationKey};
use systemprompt_identifiers::{ContextId, DocumentId, ExtensionId};

use super::error::DeviceSlotError;
use super::resolved::DeviceResolved;
use super::slot::{DeviceSlot, DeviceSlotEntry, SlotOrder, keyed};

/// What a destination opens. The first four are read models core owns;
/// `Member` is a destination a member declared, named by its key and the
/// member's own subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestinationTarget {
    Run(ContextId),
    Approval(CallId),
    Document(DocumentId),
    Feed,
    Member {
        key: DestinationKey,
        subject: String,
    },
}

/// Maps a member destination's subject to what it opens; `None` leaves the
/// target as the member declared it.
pub trait DestinationResolver: Send + Sync {
    fn resolve(&self, subject: &str) -> Option<DestinationTarget>;
}

/// A destination one member declares.
#[derive(Clone)]
pub struct DestinationDecl {
    pub key: DestinationKey,
    pub owner: ExtensionId,
    pub target: DestinationTarget,
    pub resolves: Option<Arc<dyn DestinationResolver>>,
}

impl DestinationDecl {
    #[must_use]
    pub fn member(key: DestinationKey, owner: ExtensionId) -> Self {
        Self {
            target: DestinationTarget::Member {
                key: key.clone(),
                subject: String::new(),
            },
            key,
            owner,
            resolves: None,
        }
    }

    #[must_use]
    pub fn resolving(mut self, resolver: Arc<dyn DestinationResolver>) -> Self {
        self.resolves = Some(resolver);
        self
    }
}

impl std::fmt::Debug for DestinationDecl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DestinationDecl")
            .field("key", &self.key)
            .field("owner", &self.owner)
            .field("target", &self.target)
            .field("resolves", &self.resolves.is_some())
            .finish()
    }
}

/// The destinations the admitted members declared, one per key.
#[derive(Debug, Default)]
pub struct DestinationCatalog(BTreeMap<DestinationKey, DestinationDecl>);

impl DestinationCatalog {
    #[must_use]
    pub fn get(&self, key: &DestinationKey) -> Option<&DestinationDecl> {
        self.0.get(key)
    }

    #[must_use]
    pub fn resolve(&self, key: &DestinationKey, subject: &str) -> Option<DestinationTarget> {
        let decl = self.0.get(key)?;
        let resolved = decl
            .resolves
            .as_ref()
            .and_then(|resolver| resolver.resolve(subject));
        Some(resolved.unwrap_or_else(|| match &decl.target {
            DestinationTarget::Member { key, .. } => DestinationTarget::Member {
                key: key.clone(),
                subject: subject.to_owned(),
            },
            target => target.clone(),
        }))
    }

    pub fn iter(&self) -> impl Iterator<Item = &DestinationDecl> {
        self.0.values()
    }
}

/// A member's destination declarations.
#[derive(Debug, Default)]
pub struct DestinationsBuilder(Vec<DestinationDecl>);

impl DestinationsBuilder {
    pub fn destination(&mut self, decl: DestinationDecl) -> &mut Self {
        self.0.push(decl);
        self
    }
}

/// The destinations slot: a key declared twice is refused.
#[derive(Debug, Clone, Copy)]
pub struct DestinationsSlot;

impl DeviceSlot for DestinationsSlot {
    type Builder = DestinationsBuilder;
    type Built = DestinationCatalog;
    const ORDER: SlotOrder = SlotOrder::Composition;

    fn build(
        entries: Vec<DeviceSlotEntry<Self::Builder>>,
        _r: &DeviceResolved<'_>,
    ) -> Result<Self::Built, DeviceSlotError> {
        let items = entries.into_iter().flat_map(|entry| {
            let owner = entry.owner;
            entry
                .builder
                .0
                .into_iter()
                .map(move |decl| (owner.clone(), decl.key.clone(), decl))
        });
        let map = keyed("destination", items)?;
        Ok(DestinationCatalog(
            map.into_iter()
                .map(|(key, (_, decl))| (key, decl))
                .collect(),
        ))
    }
}
