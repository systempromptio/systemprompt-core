//! The calls a client makes to the instance on a member's behalf: each
//! call's id, method, path and who may make it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use reqwest::Method;
use systemprompt_identifiers::ExtensionId;
use systemprompt_identifiers::engine::ClientCallId;

use super::error::DeviceSlotError;
use super::resolved::DeviceResolved;
use super::slot::{DeviceSlot, DeviceSlotEntry, SlotOrder, keyed};

/// Who a call is made as: the signed-in person, or the device itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CallAudience {
    Person,
    Device,
}

/// One call a member declares; `path` is relative to the instance origin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientCallDecl {
    pub id: ClientCallId,
    pub owner: ExtensionId,
    pub method: Method,
    pub path: String,
    pub audience: CallAudience,
}

/// The calls the admitted members declared, one per id.
#[derive(Debug, Default)]
pub struct ClientCalls(BTreeMap<ClientCallId, ClientCallDecl>);

impl ClientCalls {
    #[must_use]
    pub fn get(&self, id: &ClientCallId) -> Option<&ClientCallDecl> {
        self.0.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &ClientCallDecl> {
        self.0.values()
    }
}

/// A member's call declarations.
#[derive(Debug, Default)]
pub struct ClientCallsBuilder(Vec<ClientCallDecl>);

impl ClientCallsBuilder {
    pub fn call(&mut self, decl: ClientCallDecl) -> &mut Self {
        self.0.push(decl);
        self
    }
}

/// The client calls slot: an id declared twice is refused.
#[derive(Debug, Clone, Copy)]
pub struct ClientCallsSlot;

impl DeviceSlot for ClientCallsSlot {
    type Builder = ClientCallsBuilder;
    type Built = ClientCalls;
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
                .map(move |decl| (owner.clone(), decl.id.clone(), decl))
        });
        let map = keyed("client call", items)?;
        Ok(ClientCalls(
            map.into_iter().map(|(id, (_, decl))| (id, decl)).collect(),
        ))
    }
}
