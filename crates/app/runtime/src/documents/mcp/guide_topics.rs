//! The text of the `documents_guide` topics and refusal explanations.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub(super) use super::guide_refusals::refusal_text;

pub(super) const EDITING: &str = "\
Read: documents_read view outline first; each line is `<node>:<hash>| <text>`, with `# ` per \
heading level, `- ` for a list item, `| ` for a table cell and `## slide N` at each slide. The \
prefix is display only. Node ids are stable: an id names the same block in every revision \
until the block is deleted. Long lists fold to `gap blocks=N`; view node {node_id} pages one \
node and its children; view search {text} finds blocks; view meta gives head, size and who is \
in the document now; view changes {since_revision} returns only the blocks changed since that \
revision, `gap blocks=N` for unchanged runs and `gone <id>` for deletions; a block that \
only moved is not reported as changed.
Edit: documents_edit {document_id, base_revision?, ops, message, op_id?}. Ops: replace_text \
{node, expected_hash, text}; delete {node, expected_hash}; insert_after {node, kind: {type: \
heading, level} | {type: paragraph} | {type: list_item} | {type: row} | {type: text}, text}; \
str_replace {old_str, new_str} (old_str must occur once); set_cells {sheet, range, values}; \
insert_slide {after, layout, title, body}; set_text {text}; set_html {html}; append_markdown \
{markdown}; insert_from_revision {revision_id, node, after} copies a block back from history; \
restore {revision_id} alone makes an old revision the head (base_revision must be the head).
Whole file: documents_edit {document_id, content_blob_ref, base_revision, mode?} with no ops \
replaces the content with a blob you uploaded with documents_upload, byte for byte, as one \
revision (or a proposal) on the revision you read. In html, str_replace and set_html refuse a body holding scripts, \
styles, ids, inline styles or other markup they would strip (classes are kept); rewrite \
such a page whole this way.
Rich ops (html, markdown, docx, odt; a batch of only these): set_marks {node, expected_hash, \
find?, nth?, add: [{mark: bold|italic|underline|strike|code|link|color|highlight, value?}], \
remove: [mark]}; set_block_type {node, expected_hash, block: {type: paragraph} | {type: \
heading, level} | {type: list_item, level?, ordered?} | {type: quote} | {type: code}}; \
insert_table {after, rows: [[text]]}; table_insert_row / table_insert_col {table, \
expected_hash, at?, cells?}; table_delete {table, expected_hash, row? | col?} (neither deletes \
the table); insert_image {after, blob, alt?} (html, markdown and docx; in docx blob is a \
documents_upload blob_ref). Rows and columns count from 0. set_block_type gives docx and odt \
no quote or code blocks, odt takes no marks. Styles, layout, any block type, tables with \
widths, shading and merges, sections and themes: guide topic model.
Target: an anchored op names node by id with expected_hash (required), or node: {find: \"quoted text\", \
nth?, within?: node} to hit the block containing the quote; no match refuses find_none with \
the closest block. Content: replace_text and insert_after take as: \"markdown\" to write \
headings, lists, tables, bold, italic and links as native formatting.
Guards: ops apply to the head. An edit is refused only when a node it touches changed since \
you read it; edits elsewhere in the document land and the ack says merged.
Batch: every target resolves against the document as it stood before the call; ops apply in \
order, so two insert_after on one node land in op order; all ops apply or none.
Ack: an edit or create returns `written`, the lines it changed or created; anchor the next \
edit on them. Do not re-read between your own writes. op_id: a retry with the same op_id and \
the same request returns the first ack with replayed instead of applying twice, over MCP or \
REST alike; reusing an op_id for a different request refuses op_id_mismatch.
Limits: at most 200 ops per call and 1 MiB of text per op or of markdown, unless the operator \
set other limits; larger calls refuse too_large.
Skeleton then fill: lay a document out first with insert_after kind {type: pending} (or ops \
in documents_create), whose text is the intent of the section, e.g. \"Goals: three outcomes\". \
A pending block reads as kind pending with its intent as text; replace_text on its id lands the \
real content in its place. In append_markdown a line `<!-- pending: intent -->` is a pending \
block.
Comments: an edit that removes a node or quote a comment is anchored to refuses \
anchors_affected; pass allow_detach: true to land it anyway. answering: <comment_id> records \
the edit's revision on that comment.
Conflict: a guard_mismatch or stale_base means someone else edited first. The head edit wins: \
re-aim from the returned current text and never resend your old text over it.
Terse output: verbose: true on read, edit, history or list adds URIs, content hashes, codec \
paths and revision attribution; on a Markdown read it also shows the read-only block outline \
beside the source lines.";

pub(super) const SHEETS: &str = "\
Cells read as `<sheet>!<cell>:<hash>| <value>` with view cells, sheet and an A1 range such as \
A1:C9. set_cells {sheet, range, values} writes a rectangle: values is rows of cells, each a \
number, bool, string or null, and its shape must match the range; a string starting with = is \
a formula. Rows and cells are named by the node ids a read returns: insert_after on a row \
adds a row below it from tab-separated text; replace_text rewrites a row or a cell; delete \
clears it.";

pub(super) const SLIDES: &str = "\
Slides and their paragraphs are named by the node ids a read returns (verbose shows each \
id's position, slide[N]/shape[H]/p[P]). insert_slide {after: <slide id>, layout, title, body: \
[lines]} adds a slide; delete on a slide id removes it. insert_after on a paragraph takes kind \
paragraph or list_item. A shape is slide[N]/shape[H]: move_shape {node, x, y} and resize_shape \
{node, w, h} take EMU (a 16:9 slide is 12192000 by 6858000), delete_shape {node} removes it, \
and each of these names the deck as it stands when it runs. Every other id in one call names \
the deck as read.";

pub(super) const SHARING: &str = "\
documents_share {document_id | folder_id, subject_kind, subject_value, level, valid_until}. \
subject_kind is user, role or a registered subject dimension such as group or project; level \
is view, comment, edit or share (own stays with the owner). A folder grant covers its subtree. \
documents_people finds people; documents_subjects {kind, query?} finds every other subject by \
name or id (no query lists them): pass kind as subject_kind and the match's value as \
subject_value; searchable: false means that kind cannot be listed. \
Sharing needs share access, and you cannot change a grant above your own level. \
documents_share {document_id, transfer_to: user_id} makes that active user the owner and keeps \
edit for the previous owner; {document_id, revoke_all: true} removes every grant on the \
document; only the owner can do either. documents_access {document_id} reads back the owner \
and your level and, with share, each grant (expired: true once past valid_until) and the \
grants inherited from folders.";

pub(super) const COMMENTS: &str = "\
documents_comment {action: create, document_id, node, anchor?: {find, nth?}, body} anchors a \
comment to a node id from a read and, with anchor, to the nth (0-based) occurrence of find \
inside it. On a spreadsheet, {node: <sheet node>, cells: \"B2:D9\" or \"B2\"} anchors it to a \
cell range instead (not with anchor); it holds while the sheet exists, whatever its cells \
hold. A reply is {action: create, document_id, parent_id, body}. {action: list, \
document_id} returns every thread: id, anchor, author, body, parent_id, resolved_at and \
answering_revision_id. {action: resolve, document_id, comment_id, answering?: revision_id} \
resolves it; {action: reopen, document_id, comment_id} reopens a resolved one (an open one \
comes back as it is). Anchors are stable ids, so edits elsewhere never move them; an edit that deletes \
the node or the quoted words refuses anchors_affected unless allow_detach: true, and a \
detached comment keeps its node and drops its quote and cells. documents_edit answering: <comment_id> \
records the edit's revision on the comment. mentions: [user_id or email] on create or edit \
mentions active people: each is written into the body as @[Name](user:<id>) (a plain \
@<email> or @<id> in the body becomes that token, otherwise it is appended), and the body's \
tokens are the mention list. Each newly mentioned user is notified (yourself only at \
mention_options attention agent, a hand-off to your own agent); one who cannot see the \
document is given comment access in the same call, which needs your share access. \
documents_people {query, document_id?} finds people and the access each holds on the \
document. {action: edit, document_id, comment_id, body, mentions?} rewrites your \
own comment; {action: delete, document_id, comment_id} deletes yours (or any, with share \
access) and returns the remaining threads.";

#[cfg(feature = "notifications")]
pub(super) const INBOX: &str = "\
documents_inbox {action: list, since?, limit?, attention?, unread?} pages your user's \
notifications newest first; pass next_cursor as since for the next page. Items at attention \
agent are your backlog; human items are for the person. For each item: read the thread \
(documents_comment {action: list, document_id}) and its anchor (documents_read view node \
{node_id}), then reply with documents_comment {action: create, document_id, parent_id, body, \
mentions?, mention_options?: [{user_id, attention}]} and clear it with documents_inbox \
{action: mark_read, ids} (or all: true). When unsure, escalate instead of guessing: \
documents_inbox {action: escalate, id, note} hands the item to the person with your note. \
Everything you do is attributed as <user>'s agent.";

pub(super) const LIFECYCLE: &str = "\
documents_trash {document_id} moves a document to the trash: it leaves listings, and reads, \
edits and shares refuse trashed. documents_untrash \
{document_id} brings it back; trashed documents are deleted for good after the retention \
period. Both need own. documents_copy {document_id, name?, folder_id?} starts a new document \
you own from the head, with its own history. documents_update {document_id, name?, \
folder_id?} renames or moves. documents_folder {action: create, name, parent_id?} makes a \
folder (create access on the parent; no parent_id is the root); {action: update, folder_id, \
name?, parent_id?} renames it and moves it (parent_id null is the root) in one step. Moving \
a folder is administration, which agents may do only where the deployment's policy allows. \
documents_list {scope: folder | shared | mine | recent | context, folder_id?, context_id?, \
query?, sort: name | updated | recent, limit, cursor} also lists a folder's subfolders: shared \
is what others shared with you, recent is what you last edited, commented on or opened, \
context is what a conversation of yours wrote or commented on (context_id, by default this \
one; another user's is unknown_context); each item carries size_bytes and my_access.";

pub(super) const PROPOSALS: &str = "\
An edit lands on the head, or is written as a proposal: a revision off the head that a \
reviewer accepts or rejects. documents_edit mode: propose always proposes; mode: land needs \
edit access. Without mode, a caller holding comment but not edit access proposes, and an \
agent proposes in a folder whose agent edit policy (or an ancestor's) is propose; there an \
agent's mode: land refuses forbidden. The ack \
carries proposal_id; revision_id is the proposed revision and written its lines against the \
base. A newer proposal of yours on the same document supersedes your open one. \
documents_proposals {document_id} lists them; documents_proposals {action: accept | reject, \
proposal_id, note?} reviews one and needs edit access; nobody accepts their own proposal \
(self_review). Accept makes the proposed revision the head when \
the head is still its base; otherwise its ops apply again on the head, and a node changed in \
between refuses as proposal_conflict.";

pub(super) const AGENTS: &str = "\
You act for your user, never above them, and each document caps what an agent may do there: \
none (the document is invisible to you: lists, search and reads skip it), read, comment, \
suggest (your edits are written as proposals for a person to accept; the ack says so) or \
edit. Your level is the lower of your user's and the cap. The cap comes from the \
deployment's agent policy and an owner's override on the document or a folder above it, \
which can only tighten it; documents_access shows your agent_cap and why. Whatever the cap, \
agents do not share or change grants, give access by mentioning someone (mention only people \
who can already see the document), trash, untrash or delete, move or transfer, restore an \
old revision, replace the whole content (a whole file, set_text or set_html, a str_replace over \
more than half the document, or ops rewriting more than half the nodes: edit what you mean to \
change), accept and reject proposals, or copy \
a document capped below edit (a copy keeps its source's cap), unless the policy allows it: \
ask your user. Agent \
edits are limited per user per hour (agent_rate_limited).";

pub(super) const UPLOADS: &str = "\
documents_upload: send content_base64 (up to 5 MiB) and get a blob_ref back; for a larger file \
declare size and sha256 and get signed part URLs and a token, then complete it for the \
blob_ref; upload_id re-issues the token. documents_import a blob_ref as a document (name's \
extension picks the format unless format is given; the bytes are kept as uploaded, so an \
HTML page keeps its scripts), or place it as an image (guide topic model). A blob_ref is \
yours: another user's never resolves.";
