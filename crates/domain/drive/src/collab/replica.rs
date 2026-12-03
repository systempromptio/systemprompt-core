//! [`LiveReplica`]: one replica of a live document under the engine peer
//! its edit session assigned.
//!
//! Every replica configures the same mark expansion as core's engine
//! (`engine::loro::rich::TEXT_STYLES`); one that expands marks differently
//! diverges from the server's copy. Only this peer's operations go out:
//! core refuses an update carrying another peer's (`peer_not_assigned`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use loro::cursor::{Cursor, Side};
use loro::{ExpandType, ExportMode, LoroDoc, LoroMap, StyleConfig, StyleConfigMap};
use systemprompt_identifiers::DocumentNodeId;

use super::access::text_of;
use super::changes::{LiveChanges, changes};
use super::error::LiveModelError;
use crate::client::collab_wire;

const TEXT_STYLES: [(&str, ExpandType); 17] = [
    ("bold", ExpandType::After),
    ("italic", ExpandType::After),
    ("underline", ExpandType::After),
    ("strike", ExpandType::After),
    ("code", ExpandType::None),
    ("link", ExpandType::None),
    ("color", ExpandType::After),
    ("highlight", ExpandType::After),
    ("comment", ExpandType::None),
    ("font", ExpandType::After),
    ("size", ExpandType::After),
    ("superscript", ExpandType::After),
    ("subscript", ExpandType::After),
    ("caps", ExpandType::After),
    ("field", ExpandType::None),
    ("footnote", ExpandType::None),
    ("mention", ExpandType::None),
];

/// One replica of a live document: the Loro document, how far this peer's
/// own operations have been sent, and the counter its fresh ids come from.
#[derive(Debug)]
pub struct LiveReplica {
    doc: LoroDoc,
    sent: Option<i32>,
    minted: u64,
}

impl LiveReplica {
    pub fn open(snapshot: &[u8], peer: u64) -> Result<Self, LiveModelError> {
        let doc = LoroDoc::new();
        configure(&doc);
        if !snapshot.is_empty() {
            doc.import(snapshot)?;
        }
        doc.set_peer_id(peer)?;
        let sent = doc.oplog_vv().get(&peer).copied();
        Ok(Self {
            doc,
            sent,
            minted: 0,
        })
    }

    #[must_use]
    pub fn peer(&self) -> u64 {
        self.doc.peer_id()
    }

    pub fn snapshot(&self) -> Result<Vec<u8>, LiveModelError> {
        Ok(self.doc.export(ExportMode::Snapshot)?)
    }

    #[must_use]
    pub fn version(&self) -> Vec<u8> {
        self.doc.oplog_vv().encode()
    }

    pub fn take_update(&mut self) -> Result<Option<Vec<u8>>, LiveModelError> {
        self.doc.commit();
        let peer = self.peer();
        let now = self.doc.oplog_vv();
        let own = now.get(&peer).copied();
        if own == self.sent {
            return Ok(None);
        }
        let mut from = now;
        match self.sent {
            Some(counter) => {
                from.insert(peer, counter);
            },
            None => {
                from.remove(&peer);
            },
        }
        let update = self.doc.export(ExportMode::updates(&from))?;
        self.sent = own;
        Ok(Some(update))
    }

    pub fn apply_update(&mut self, update: &[u8]) -> Result<LiveChanges, LiveModelError> {
        self.doc.commit();
        let before = self.doc.state_frontiers();
        let status = self.doc.import(update)?;
        if status.pending.is_some() {
            return Err(LiveModelError::DependenciesMissing);
        }
        let after = self.doc.state_frontiers();
        if before == after {
            return Ok(LiveChanges::default());
        }
        Ok(changes(&self.doc, &before, &after))
    }

    pub fn cursor_token(&self, block: &DocumentNodeId, offset: usize) -> Option<String> {
        let map = self.locate(block)?.map;
        let cursor = text_of(&map)?.get_cursor(offset, Side::Left)?;
        Some(collab_wire::encode(&cursor.encode()))
    }

    #[must_use]
    pub fn cursor_offset(&self, token: &str) -> Option<usize> {
        let bytes = collab_wire::decode(token)?;
        let cursor = Cursor::decode(&bytes).ok()?;
        self.doc
            .get_cursor_pos(&cursor)
            .ok()
            .map(|pos| pos.current.pos)
    }

    pub(crate) const fn doc(&self) -> &LoroDoc {
        &self.doc
    }

    pub(crate) fn mint(&mut self) -> DocumentNodeId {
        self.minted += 1;
        DocumentNodeId::new(format!("c{:x}-{}", self.peer(), self.minted))
    }

    pub(crate) fn new_entry(
        &mut self,
        list: &loro::LoroMovableList,
        at: usize,
    ) -> Result<(DocumentNodeId, LoroMap), LiveModelError> {
        let id = self.mint();
        let map = list.insert_container(at.min(list.len()), LoroMap::new())?;
        map.insert("id", id.as_str())?;
        Ok((id, map))
    }
}

fn configure(doc: &LoroDoc) {
    let mut styles = StyleConfigMap::new();
    for (key, expand) in TEXT_STYLES {
        styles.insert(key.into(), StyleConfig { expand });
    }
    doc.config_text_style(styles);
}
