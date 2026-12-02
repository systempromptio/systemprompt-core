//! The text document: the root list `blocks` read into [`LiveBlock`]s with
//! their inline runs, and the typed writes a block editor makes.
//!
//! Block kinds, marks, tables and opaque blocks are ported from the web
//! workspace (`doc/schema.js`, `model.js`, `write.js`, `table-model.js`,
//! `opaque.js`): a block's `kind` is JSON, its `text` a rich text whose
//! flag marks are `true` and valued marks their string; a table keeps
//! `{"type":"table"}` and holds `props` and `rows` of `{id, cells}`, each
//! cell `{id, props, blocks}`. Images and native markup are opaque: read,
//! shown, never edited or removed. Every block, row and cell keeps a stable
//! id; a new one is minted from the replica's peer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod blocks;
mod kind;
mod locate;
mod model;
mod read;
mod table;
mod text;

pub use model::{
    LiveBlock, LiveBlockKind, LiveCell, LiveDocument, LiveMark, LiveMarkKey, LiveMarks,
    LiveMention, LiveOpaque, LiveRow, LiveRun, LiveTable, OpaqueLabel,
};
pub(crate) use read::read_block;
