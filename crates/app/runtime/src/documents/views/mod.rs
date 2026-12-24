//! Transport-neutral document views.
//!
//! Each view is assembled once here, as a plain struct or hashlines, and
//! returns `DocumentsError`:
//! the MCP tools and the HTTP routes both call it, so both surfaces answer
//! alike. The read views are outline, text, changes, node, search, meta,
//! range, cells and model; `access_view`, `folder_access_view` and
//! `comments_view` read sharing and comment threads; `people_search_view`
//! and `people_lookup_view` name the people a caller can mention;
//! `subjects_search_view` names the subjects of any kind a document can be
//! shared with;
//! `proposal_lines`
//! renders what a proposal changes; `edit_ack` renders a landed write's
//! acknowledgement.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod access;
mod acks;
mod lines;
mod meta;
mod model;
mod outline;
mod people;
mod read;
mod records;
mod subjects;
mod touched;
mod types;

pub use access::{
    AccessOutput, AccessRequestItem, AgentCapItem, GrantEventItem, GrantItem, InheritedFrom,
    access_view, folder_access_view,
};
pub use acks::edit_ack;
pub use lines::{
    MAX_LINES, MAX_WRITTEN, RenderedLines, parse_cell, render, split_cell_id, structured_line,
    written_lines,
};
pub use outline::{
    ProposalChange, ProposalChangeKind, change_lines, node_lines, outline, proposal_changes,
    proposal_lines, search_lines,
};
pub use people::{
    DEFAULT_PEOPLE, PeopleOutput, PeopleSearch, PersonItem, people_lookup_view, people_search_view,
};
pub use read::read_view;
pub use records::{CommentAnchorItem, CommentItem, CommentOutput, CommentRangeItem, comments_view};
pub use subjects::{DEFAULT_SUBJECTS, SubjectItem, SubjectsOutput, subjects_search_view};
pub use touched::{shown_written_lines, touched_lines};
pub use types::{DocumentMeta, EditOutput, EditingNow, NodeRange, ReadInput, ReadOutput, ReadView};
