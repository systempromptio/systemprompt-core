//! What an MCP server may declare about a tool's steps.
//!
//! A tool definition's `_meta` may hold an object under [`STEP_META_KEY`]
//! whose entries a native engine copies into the stored metadata of every
//! completed step that ran the tool. Only scalar entries are copied (a
//! boolean, a number, or a string of at most
//! [`MAX_STEP_METADATA_VALUE_LEN`] bytes), under a non-empty key of at most
//! [`MAX_STEP_METADATA_KEY_LEN`] bytes, and at most
//! [`MAX_STEP_METADATA_ENTRIES`] of them; a key or string holding a control
//! character is dropped, and anything else is ignored. A key a core reader
//! takes meaning from is refused outright: `skill`, `denied`, `reason`,
//! `feedback`, `session_id`, `agent`, `todos`, and the MCP step's own
//! `server`, `tool`, `title`, `truncated` and `structured`. [`RECALL`]
//! (`true`) states that the tool reads shared memory.
//!
//! A tool's `_meta` may also name, under [`TOOLSET_META_KEY`], the toolset
//! that serves it; a native engine groups deferred tools by it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub const STEP_META_KEY: &str = "io.systemprompt/step";

pub const TOOLSET_META_KEY: &str = "toolset";

pub const RECALL: &str = "recall";

pub const MAX_STEP_METADATA_ENTRIES: usize = 8;

pub const MAX_STEP_METADATA_KEY_LEN: usize = 64;

pub const MAX_STEP_METADATA_VALUE_LEN: usize = 256;
