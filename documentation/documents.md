# Shared Document Store

How systemprompt-core stores, versions, permissions and syncs documents: Word, Excel, PowerPoint, OpenDocument, HTML, Markdown and plain text, edited by people and by agents.

The document store lives in the `files` domain (`crates/domain/files/src/documents`). It adds folders, content-addressed revisions, grants, locks and presence on top of the existing `FileStorage` backend. Postgres holds metadata only. The bytes of every revision live in the configured storage backend (local, GCS or S3).

## Guarantees and limits

- **Stable ids.** Every block of a document has an opaque id (`<writer>.<counter>`) that names the same block in every revision until the block is deleted. A deleted id is never reused.
- **Node guards.** An edit names the block it changes by id and by the hash of the text it read. It is refused only when that block changed at the head; edits elsewhere never conflict.
- **Merge on the head.** Edit operations always apply to the head, whatever revision they were read from; a commit whose base moved is landed and marked merged. Whole-file uploads on a stale base merge three-way (text formats) or are diffed into guarded operations (Office formats), or are refused as a conflict that names the head and the base.
- **Atomic landing.** A revision, its node ids, its op-id acknowledgement and the head move commit in one transaction on the primary database. A commit that loses a race leaves nothing behind.
- **Idempotency.** A write carrying an `op_id` is applied once per user and request; a repeat answers the stored acknowledgement, a different request under the same `op_id` is refused.
- **One refusal vocabulary.** Every client error, over MCP and HTTP, is one of 23 stable codes with the same typed detail on both surfaces.
- **Fail-closed access.** A caller who holds no level on a document is answered `not_found` and learns nothing, not even the owner. Grants, folder policy and the authz hook must all allow; a provider error is a refusal.
- **Bounded inputs.** Uploads, operation counts, text sizes, comment bodies, live-edit updates, cursors and PDF page counts are capped by `files.documents` configuration; a request over a cap is refused as `too_large` (HTTP 413).
- **No outbound traffic.** Rendering, previews and PDF export fetch nothing remote and start no subprocess.

## Model

- **Folders** form a tree. Each folder stores its materialised ancestors, so a grant on a folder covers its whole subtree. Folder names are unique within a parent.
- **Documents** belong to a folder, carry one format and point at a head revision. Names always carry the format extension.
- **Revisions** form a chain. Each revision records its parent, the SHA-256 of its bytes, an author, an actor kind (`user`, `agent`, `bridge`, `import`, `system`), the origin that produced it, for structured edits the edit operations, and the request it was written in: session, conversation context, trace, task and, for an agent, the user it acted for. The `report_document_revisions` view exposes these columns with each revision's size, hiding a deleted author's rows.
- **Blobs** are stored once per SHA-256 under `documents/blobs/<sha[0..2]>/<sha>`. Identical content is shared across revisions. The static `/files/*` server only serves `files/`-prefixed ids, so blobs are reachable only through the authorised document routes.

The head of a document moves with a compare-and-swap on the previous head, so concurrent writers never overwrite each other silently.

### Folder ids for extensions

A member reads folder ids only through the `document-folder-ids` install conferral: it declares `c.conferral(InstallConferral::DocumentFolderIds)`, and once admitted reads its handle with `r.document_folder_ids()?` in a provide fn, factory or slot build. A member that did not declare the row gets a missing dependency. The handle answers two questions and returns identifiers only:

| Call | Returns |
|---|---|
| `find_root(owner, name)` | the id of the live root folder `owner` holds under `name`, or none. Root folder names are unique per owner and matched exactly. |
| `list_subtree(folder)` | the folder and its live descendants, shallowest first; empty when the folder is trashed or unknown. |

It reads with the instance's authority and makes no access decision, so it can tell whether any user holds a root folder of a given name. It is for member code acting for the instance, such as a job or a brain capture filter scoped to a folder subtree. Code that answers a person's request checks that person's access through the document routes or the access service instead.

## Formats and the codec seam

| Format | Extension | Codec feature |
|---|---|---|
| Word | `.docx` | `office` |
| Excel | `.xlsx` | `office` |
| PowerPoint | `.pptx` | `office` |
| OpenDocument text, spreadsheet, presentation | `.odt`, `.ods`, `.odp` | `office` |
| HTML | `.html` | always |
| Markdown | `.md` | always |
| Plain text | `.txt` | always |

Every format is handled through one trait, `DocumentCodec` (`systemprompt-provider-contracts`). A codec projects bytes into a tree of nodes, applies edit operations, renders an HTML preview, extracts plain text for search and instantiates templates. An extension contributes its own codec with `c.slot::<DocumentsSlot>().codec(f)` (`systemprompt_files::contract`). For each format the registry picks the codec with the highest `priority()` (core codecs report 100), so an extension can replace a core codec.

Office codecs edit by rewriting only the parts they touch inside the package (for example `word/document.xml`) and copy every other entry byte for byte. Styles, formulas and unknown elements survive an edit.

The `office` feature of `systemprompt-files` is exposed by the facade as `files-office` (included in `reference`). Without it the HTML, Markdown and text codecs remain.

### Projections and anchors

A codec projects a document into nodes with a kind, text, an 8-hex-character hash of the normalised text and a positional path, for example `body/p[12]` in Word, `sheet[Sales]/B7` in Excel, `slide[3]/shape[2]/p[0]` in PowerPoint and `line[N]` in Markdown and text. A path names a position, so it shifts when a block is inserted above it.

The service gives every node an opaque, stable id instead: `<writer>.<counter>`, where the writer is a short tag of the session or execution that committed the revision and the counter rises per writer within the document. Ids are stored per revision. A new revision inherits its parent's ids by aligning blocks of the same kind and hash, keeping ids for changed blocks between aligned ones, retiring the ids an edit deleted and minting ids for inserted blocks. An id therefore names the same block in every revision until the block is deleted, and the tool surface, `document://<document>#<node>` addresses and acknowledgements use ids only. The positional path stays available as a debug field.

A line in the hashline read format pairs the id with its hash: `k3x9q2.14:a3f1c2d0| text`, or `Sales!B7:9c2e1f0a| 1234.5` for a cell.

Edit operations are `ReplaceText`, `InsertAfter`, `Delete`, `SetCells`, `InsertSlide`, `StrReplace`, `SetHtml`, `SetText`, `AppendMarkdown`, `Restore` and `InsertFromRevision`. Operations that target a node carry the hash the writer saw (`expected_hash`), or quote the block's text.

## Templates

New documents are created from a template. Two seams supply them:

- `DocumentTemplateProvider`, contributed with `c.slot::<DocumentsSlot>().template_provider(f)`, for templates compiled into an extension.
- YAML files under `<services>/documents/templates/*.yaml`, each declaring `id`, `format`, `name`, `description`, `file`, an optional `priority` and `placeholders` (`key`, `label`, optional `default`).

The registry merges both sources and the highest priority wins per template id. Two catalog files that declare the same id are rejected. Core ships blank templates for text, Markdown and HTML, and with `office` for docx, xlsx, pptx, odt, ods and odp. They are generated by the codecs, so no binary fixtures are involved.

## Access model

Access is checked in two steps and both must pass.

1. **Grants.** A grant names a subject (`subject_kind`, `subject_value`), a level and an optional expiry. Levels are ordered `view < comment < edit < share < own`. The subject kinds are `user`, role names and every dimension contributed through the subject-attribute provider seam (`Contributions::subject_attributes`), such as group or project in an extension. A subject holds the highest unexpired level granted on the document, its folder or any ancestor folder, up to `share`. Only the owner holds `own`: it is never granted, and actions that need it belong to the owner alone. Creating a folder grants its creator `share` over the subtree.
2. **Policy.** The authz hook must allow a `document.access` request whose entity is the nearest folder. Folders are registered as authz entities when created, and a boot reconcile registers any that are missing, so an operator governs folders in `rules.yaml` like any other entity. Documents at the root are checked against a root folder entity.

Administrators are not special-cased. They reach documents through grants to their role. Everything fails closed: an unknown target, a subject provider error or a hook denial is a refusal, never a partial answer. Hook decisions appear in the governance audit trail. Listings filter in SQL with the same grant predicate. Anonymous share links are not part of this release.

Required levels: view and read need `view`, edit and commit need `edit`, listing or changing grants needs `share`. Deleting, trashing, restoring, moving, transferring ownership and revoking every grant are the owner's.

A caller who holds no level on a document or folder is answered `not_found`, never `forbidden`, and is not told the owner. A refusal names the owner only to a caller who holds some level. Reading access back (`documents_access`, `GET /{id}/access`) shows the owner and the caller's level to every member; the grants and inherited grants are shown only to holders of `share`.

### Sharing

- `share` refuses level `own` (`invalid_params`), and refuses to change a grant whose subject already holds more than the caller (`forbidden` with `existing_level`).
- Transferring ownership names an active user; any other recipient is refused with `unknown_subject`. The previous owner keeps `edit`.
- Revoking a grant, revoking every grant and a grant's expiry remove the presence rows of the users it named, which also ends their live editing state. Role subjects are resolved to their active members; dimension subjects have no reverse index and rely on the recipient filter below.
- A grant past its `valid_until` grants nothing. Until the presence sweep deletes it, listings and access read-backs mark it `expired: true`.
- The subject must exist: an active user, a role in the role catalogue (the built-in `admin` and `user`, the roles extensions declare, and every role an active user holds), or a dimension value its provider lists. A dimension whose provider cannot list its values accepts any value. Anything else is refused with `unknown_subject`.
- `GET /api/v1/documents/subjects?kind=&q=&limit=` searches subjects for a share dialog: users whose display name, name, full name or id has a word starting with each word of `q` (at most four words, in any order, case and common Latin accents ignored; `.`, `-` and `_` also separate words), or, when `q` contains `@`, only the active user whose verified email address equals it; a result shows no address the caller did not type. It also lists roles from the catalogue, and dimension values from providers that can list them, up to 20. A kind that cannot be listed answers `searchable: false`.
- A share may carry a `message` of at most 1 KiB, sent on `document.shared` and shown in the bridge notification.
- Folders are shared the same way as documents, over MCP (`documents_share` with `folder_id`) and REST (`/api/v1/document-folders/{id}/grants`). An access read-back lists each inherited grant with `inherited_from: {folder_id, name}`.

### Grant audit log

Every grant change writes a `document_grant_events` row in the same statement: `granted`, `changed` (with the old and new level), `revoked`, `revoked_all`, `transferred` and `expired` (from the presence sweep, with no actor). Each row records the target, the subject, the levels, `valid_until`, the acting user and the request's trace id. Holders of `share` read the newest 100 rows with `documents_access` `history: true` or `GET /{id}/access?history=true` on a document or a folder; callers below `share` never see them. The `report_document_sharing` view exposes the log for reporting and hides rows whose acting user has since been deleted.

### Access requests

With `files.documents.accessRequests` on, a signed-in user who holds no level on a document can ask its owner for one: `POST /api/v1/documents/{id}/access-requests {level, message?}`. A user holds at most one open request per document; a second is refused with `access_request_open`. The owner receives `document.access_requested`. Holders of `share` see open requests in `documents_access` and `GET /{id}/access` (and in the share dialog), and answer with `POST /{id}/access-requests/{rid}/grant` or `/decline`. Granting shares the requested level with the requester under every sharing rule above and writes the audit log; a request already answered is refused with `access_request_closed`.

A caller with no level is still answered `not_found`. With access requests on, a signed-in caller's refusal on a document that exists also carries `can_request: true`, which tells that caller the document exists. That is the trade-off of the setting, and why it is off by default: with it off, a document you cannot open is indistinguishable from one that does not exist.

### Sharing outside the instance

Two channels share a document with someone the instance does not know. Both are off by default and governed by `files.documents.externalSharing`; the policy is checked when a link or invite is made and again on every open, so tightening it closes links already handed out.

- **Public link (read-only).** `POST /api/v1/documents/{id}/public-links {password?, days?}` returns the link once: `{link, token, path}`, where `path` is `/s/{token}`. The token is 256 random bits; only its SHA-256 is stored, so it cannot be shown again. An optional password (8 to 72 bytes) is stored only as its bcrypt hash. A link lives `days` (default and ceiling `maxLinkDays`). `GET /{id}/public-links` lists links with their open count; `DELETE /{id}/public-links/{link_id}` revokes one.
- **Invite (view or comment).** `POST /api/v1/documents/{id}/invites {email, level, days?}` addresses one email at `view` or `comment` and returns `{invite, token, path}` once. **The platform sends no email**: the sharer, or the client application, delivers the link by its own means. The link reads the document anonymously, whatever the invite's level. To comment, the invitee signs in to the instance and calls `POST /api/v1/documents/invites/claim {token}`; the claim succeeds only for a caller whose **verified** email is the invite's, turns the invite into an ordinary `user` grant at its level (never lowering a level they already hold), closes the anonymous link and sends the Drive-change hint. Any mismatch answers the same `not_found` as an unknown invite. `GET /{id}/invites` and `DELETE /{id}/invites/{invite_id}` list and revoke.
- **Who may share.** Creating, listing and revoking needs `share` on the document and the same step-up as a grant. Agents are refused whatever their cap: only a person hands a document outside the instance. There are no MCP tools for these channels for that reason.
- **Opening `/s/{token}`.** `GET` serves the head revision; `POST` with a form field `password` opens a password link. The route reads no session and sets no cookie. Responses carry `Cache-Control: no-store`, `Referrer-Policy: no-referrer`, `X-Robots-Tag: noindex, nofollow` and a sandboxing CSP: an HTML document is served inline under the rendered view's policy, Markdown and text inline as plain text, any other format as a download. An unknown, revoked, expired, claimed or policy-withheld link, a trashed document and a missing or wrong password all answer one identical `404` page that offers the password form. After 5 wrong passwords for one link from one client address within 15 minutes, the next attempt answers `429`.
- **Audit.** Each create, open, revoke and claim writes a grant audit log row: `public_link.created`, `public_link.opened`, `public_link.revoked`, `invite.created`, `invite.claimed`, `invite.revoked`. Discovery advertises `endpoints.documents.publicLinks` and `externalInvites`.

## Revision engine

`DocumentService` is the single write path for MCP, HTTP and the bridge. A commit carries an optional base revision and either whole bytes or edit operations.

- **Edit operations apply to the head, in every format.** Each anchored operation names a node by id and quotes its hash (`expected_hash` is required for an id target; a quote target resolves its own). A commit is refused only when a node it touches changed at the head; the refusal carries that node's current text. An edit elsewhere in the document does not conflict, and a commit that landed while the head moved past its base is marked as merged. The base only says which revision the ids and hashes were read from.
- **Whole-document operations.** `set_text`, `set_html` and `restore` touch every node, so they apply only when their base is the head.
- **Bytes on the head.** Whole bytes whose base is the head are stored as given.
- **Bytes on a stale base, text formats.** HTML, Markdown and text are merged three-way against the common base. An overlapping change is reported as a conflict.
- **Bytes on a stale base, Office formats.** The upload is diffed against its base: a changed heading, paragraph or list item becomes a text replacement, a removed one a delete and a new one an insert after its previous sibling. The diff is checked to rebuild the upload from the base, then applied to the head under the same node guards and marked as merged. The rebuilt blocks must match the upload in formatting as well as text, compared by the codec's per-block style hash (Word paragraph and run properties, PowerPoint run properties, OpenDocument style names), so a stale upload that changes formatting is never landed without it. A change the diff cannot express, such as an added table, a removed slide or a formatting change, is reported as a conflict that names the head and the base.
- **History.** `restore` makes an earlier revision the head as a new revision, and `insert_from_revision` copies a block from an earlier revision, so text is never retyped. Word copies paragraphs with their runs and whole tables, and PowerPoint copies text paragraphs, in their native markup; other formats copy a block's text. A block a codec cannot copy intact, such as one that refers to an image or a link, is refused as `unsupported_op`.
- **Landing.** A commit lands in one transaction on the primary database: the revision, its node ids, the op id acknowledgement and the head's compare-and-swap commit together or not at all, so a commit that loses a race leaves no revision behind. The swap also refuses when another holder has the lock. History, the changes feed, `restore`, `insert_from_revision` and reads at a revision accept only landed revisions; a proposed revision is reached through its proposal.
- **Node ids.** Ids are `<writer>.<n>`, minted from a per-writer counter on the primary, so concurrent commits never mint the same id. A block an operation rewrote keeps its id; a block that moved keeps its id; a deleted block's id is never reused. In a stale Office upload a paragraph changed in place keeps its id, and elsewhere a block keeps an id only when its text is similar to the old block's. The changes view compares content, so a block that only moved is not reported as changed.
- **Idempotent writes.** A write may carry an `op_id`. Its acknowledgement (revision, parent, merged-from revision, operation count, and the nodes written and created) is stored in the commit's own transaction for seven days, bound to the caller and a digest of the request. A repeat of the same request by the same user, over MCP or HTTP, returns the stored acknowledgement marked as replayed instead of applying again, also when two calls race; a different request under a used `op_id` is refused as `op_id_mismatch`.
- **Locks.** A lease held by another holder (bridge, editor or agent) refuses the commit.
- **Size.** Uploads are bounded by `maxUploadBytes`, and requests by the input limits (see Configuration); a request over a limit is refused as `too_large` (HTTP 413).

Each commit updates the per-document search index (full-text over the extracted plain text). A search query is parsed as a web search: a quoted phrase must appear as written, `-word` excludes a word and `or` joins alternatives, and every other term is required. When no document the caller can see carries every term, the search answers with the documents carrying any of the positive terms instead, those with more of the words, closer together, first; documents the caller cannot see never decide which form is used, and every page of one query uses the same form. A query with no positive term finds nothing. The cost of one search is bounded: the query is cut to 256 characters, and the any-term form keeps at most 32 positive terms and 32 exclusions. Trash, folder and grant visibility are applied to every matching document first, so documents the caller cannot see are never counted and decide nothing. At most 2,000 visible matches are ranked (documents carrying every term first, then by cover density over the any-term form, then by document id). Because documents carrying every term rank first, the form is the one the caller's whole visible set gives; when more than 2,000 visible documents match, the answer is drawn from the 2,000 best-ranked. The ranking does not depend on the page, so every page of one query uses the same form. A search that would take longer than 2 seconds is refused as `invalid_params` (HTTP 400) with a message saying it matches too many documents and should be narrowed. Presence and locks emit `document.presence`, `document.lock` and `document.conflict` events on the AgUi stream (`/api/v1/stream/agui`), delivered to the owner and to users with presence on the document who still hold `view` or better when the event is emitted. A revision emits `document.revision.created` on the document's live channel only (see [Live co-editing](#live-co-editing)), never on a user's AgUi stream. What a user's stream receives instead is `document.drive.changed` (`{"v": 1}`), sent to every user who holds `view` or better on the document when it is sent: the owner and the members of each grant subject on the document and its folder chain (at most 500 per subject). The audience is capped at 500 users in all: the owner and the revision's author always, then the others in user-id order; the cap is logged, and users past it pick the change up from their next poll. It names no document, revision or author; the client re-reads its change feed, which is filtered by access. The same hint follows a document's rename, move, trash and restore, a grant written or removed, an ownership transfer, and a folder's creation, rename, move and deletion. A folder's hint goes to its owner and the members of every grant subject on the folder, its ancestors and the folders below it. A change that takes access away also reaches the users who held it before the change, so the document leaves their Drive at once: the document's access holders for a move or a trash, the members of the removed grant's subject for a revoke, and for a deleted folder its audience and the owners of the documents in it. A grant that expires sends no hint. Hints are coalesced per document or folder on each replica, at most one every two seconds, and if the audience cannot be resolved, before the change or when the hint is sent, no hint is sent and the client's poll covers the change. Comments emit `document.comment.created`, `document.comment.resolved` and `document.comment.reopened` to the same users. A grant emits one `document.shared` per recipient: the user it names, or each active member of the role it names (at most 500, the truncation logged), never the sharer. Each carries `recipient_user_id`, `document_name`, `shared_by`, `level` and the share `message`. An ownership transfer emits `document.ownership_transferred` to the new owner, the previous owner and present users. Clients filter on the `document.` prefix.

The seventeen document event names are `document.revision.created`, `document.drive.changed`, `document.presence`, `document.lock`, `document.conflict`, `document.collab.update`, `document.comment.created`, `document.comment.resolved`, `document.comment.reopened`, `document.shared`, `document.ownership_transferred`, `document.proposal.opened`, `document.proposal.accepted`, `document.proposal.rejected`, `document.proposal.superseded`, `document.awareness` and `document.access_requested`. The document-scoped live channel (see [Live co-editing](#live-co-editing)) adds its own `document.live.ready`, `document.live.resync` and `document.live.closed` frames.

## MCP tools

Document tools are exposed through MCP and authorise as the calling user, never as the server. There are twenty-one tools (twenty when the installation is built without notifications, which drops `documents_inbox`). Read-only tools are annotated as such.

A tool call is an agent acting for the user, attended when its token says a person is at the host. The bridge mints such a token for a desktop host the user enrolled in the browser: through the session exchange, or by exchanging at `/v1/auth/bridge/pat` the device key that `/v1/auth/bridge/session-pat` issues. A user-created PAT, and any token carrying a purpose, is unattended. Attended means a person is at the host, not that they approved each call.

| Tool | Purpose |
|---|---|
| `documents_list` | Documents by scope: one folder with its subfolders, documents shared with the caller, the caller's own, the ones the caller last edited, commented on or opened, or (`scope: context`) the ones a conversation of the caller's wrote a revision or comment on, by default the calling conversation. Filtered by name, sorted by name, last update or last touch, paged by cursor. Each item carries its size and the caller's access level. |
| `documents_search` | Full-text search over the head revision of every visible document. |
| `documents_create` | Create from a template, optionally applying edit operations in the same first revision. |
| `documents_read` | A revision as hashlines, by outline, text, node range, one node, spreadsheet cells or search; the changes since a revision; or the document's metadata and who is in it now. |
| `documents_edit` | Apply edit operations as one revision on the head, guarded per node, optionally idempotent by `op_id`. `answering` records the revision on a comment; an edit that removes text a comment is anchored to is refused unless `allow_detach` is set. In place of `ops`, `content_blob_ref` names a blob the caller uploaded with `documents_upload` as the document's whole new content, written on the `base_revision` the caller read (required with it), checked as the document's format and landed byte for byte (or proposed); an agent lands it only where the agent access policy allows `replace_content`. |
| `documents_comment` | Create, list, resolve and reopen comment threads anchored to a node and, optionally, a quote inside it or, on a sheet node, a cell range. |
| `documents_history` | Revisions, newest first, with `author`, `actor`, `at` (to the second) and message, and with `verbose` the session, context, trace, task, on-behalf-of user, the agent and OAuth client that wrote it, and the context's name when the caller owns that conversation. |
| `documents_proposals` | A document's proposals with their status, or, with `action: accept` or `reject`, review one with an optional note (needs edit access). |
| `documents_share` | Grant a subject access to a document or a folder subtree with an optional `message`, transfer a document's ownership, or revoke every grant on it. |
| `documents_access` | The owner, the grants on a document with each subject's display name, the grants it inherits from its folders with the folder named, and the caller's level; for holders of `share`, open access requests and, with `history: true`, the grant audit log. |
| `documents_copy` | A new document owned by the caller from another document's head, with its own history. |
| `documents_update` | Rename a document or move it to another folder; `folder_id: null` moves it to the root. |
| `documents_folder` | `action: create` makes a folder under `parent_id` (absent or null for the root) and needs create access on the parent; `action: update` renames a folder (edit access) and moves it (`parent_id`, null for the root) in one transaction. Moving a folder is an administrative action, which an agent may take only where the agent access policy allows it. Subfolders are listed by `documents_list`; deleting a folder and setting its agent edit policy stay on the REST API. |
| `documents_trash` | Move a document to the trash. |
| `documents_untrash` | Bring a trashed document back. |
| `documents_export` | A signed ten-minute download link, or the sanitised HTML preview returned in the result's structured content. |
| `documents_upload` | Put a file in the store and answer its `blob_ref`: inline as base64 up to the inline limit, or as a resumable upload of signed parts. |
| `documents_import` | A document from a `blob_ref` the caller uploaded, named by `name` and placed in `folder_id`; the name's extension picks the format unless `format` is given, and any other blob becomes a `file` document. The bytes are stored as uploaded once the format's codec has parsed them, so an HTML page keeps its scripts and styles. Another user's blob is `not_found`, a blob that did not pass the format's content check is `invalid_params`, and one past the document upload limit is `too_large`. |
| `documents_guide` | Working detail by topic: the eight topics `editing`, `formats`, `sheets`, `slides`, `sharing`, `comments`, `lifecycle` and `proposals`, plus `refusal.<code>` for each of the 29 refusal codes. |
| `documents_people` | Find people to mention or share with. |
| `documents_inbox` | The caller's notifications, while the `notifications` member is admitted. |

**Conversation attribution.** `documents_create`, `documents_edit`, `documents_comment`, `documents_proposals`, `documents_copy` and `documents_import` take an optional `context_id`, which attributes the write to that conversation and takes precedence over the connection's `x-context-id` header; `documents_import` also takes a `message` for the first revision. Without either, a write is attributed to the context derived from the caller's session. Any other id must be a conversation the calling user owns (`POST /api/v1/core/contexts` creates one with a title); one they do not own and one that does not exist are both refused as `unknown_context`. A revision records the agent and the OAuth client of the token that wrote it, and a comment records its conversation and client beside the agent. A context's name appears in history and comment listings only for the user who owns it. An agent turn run by the platform's own AI service materialises its conversation as the user's context before its tool calls go out, so its writes are attributed to it.

The server `instructions` carry the working contract in seven points: read the outline first; edit by node id and hash or by quote in one call, with an `op_id` so a retry is safe; anchor the next edit on the acknowledgement and resume later with the changes since your last revision; on `guard_mismatch` or `stale_base` the head edit wins, so re-aim from the returned text and never resend the old text; do not re-read between your own writes; an edit may land as a proposal, which a reviewer accepts with `documents_proposals`; and a file is brought in with `documents_upload`, then `documents_import` of the returned `blob_ref`. The whole `tools/list` stays under 10 KiB on the wire.

**Reading.** A line is `<node>:<hash>| <text>`; a cell is `<sheet>!<cell>:<hash>| <value>`. The text shows structure as the outline does: `# ` by heading level, `- ` for a list item, `| ` for a table cell and `## slide N` at each slide. The outline folds a run of list items after three as `gap blocks=N`. `view: node` reads one node and its children, `view: search` the blocks containing a text, `view: meta` the name, place, access, head, size and who is present, and `view: changes` with `since_revision` the blocks changed since that revision, a `gap blocks=N` line for each run of unchanged blocks and a `gone <id>` line for each deleted block.

**Editing.** Operations are `replace_text`, `insert_after`, `delete`, `str_replace`, `set_cells`, `insert_slide`, `set_text`, `set_html`, `append_markdown`, `restore` and `insert_from_revision`. Text documents (`html`, `markdown`, `docx`, `odt`) also take the rich-text and table ops `set_marks`, `set_block_type`, `insert_table`, `table_insert_row`, `table_insert_col`, `table_delete` and `insert_image` (HTML and Markdown only). A batch of these applies through the document's `RichText` model, is validated like a live update, and may not mix with other ops; every block it does not change keeps its native markup. In `docx`, links are written as `w:hyperlink` elements with an external relationship. Every target in a call resolves against the document as it stood before the call, operations apply in order, and all apply or none. Each codec reports the node kinds `insert_after` accepts for its format. Every write takes a revision message, which history shows. In HTML, `str_replace` and `set_html` are refused with `unsupported_op` when the resulting body holds markup the codec's sanitiser drops (a script, a `<style>` element, an `id` or inline `style` attribute, an event handler, a comment or another attribute outside its allowlist; `class` is kept), rather than silently stripping it; such a page is rewritten whole with `content_blob_ref`. Rich-text ops and live checkpoints regenerate the blocks they change without those blocks' attributes. An agent's `str_replace` whose `old_str` covers more than half of a document of three or more nodes counts as a broad rewrite and needs the agent access policy's `broad_rewrite`.

**Placeholders.** A `pending` block stands for content still to be written and carries its intent as text, so a document can be laid out as a skeleton and filled section by section. `insert_after` takes kind `pending`, and in Markdown content a line `<!-- pending: intent -->` is a pending block. Each format stores it natively: a highlighted run reading `[pending: intent]` in Word, a text paragraph in PowerPoint and OpenDocument, a cell in a spreadsheet, a `<p data-pending="intent">` in HTML, the comment followed by the intent in italics in Markdown, and a `[pending: intent]` line in text. A read shows it as kind `pending`; `replace_text` on it writes ordinary content in its place.

**Comments.** A comment is anchored to a stable node id and, optionally, to the nth occurrence of a quote inside that node; a reply carries its parent's anchor. Edits elsewhere never move an anchor. An edit that deletes the node or the quoted words is refused with `anchors_affected`, listing the comments, unless it sets `allow_detach`; a detached comment keeps its node and drops its quote. Bridge uploads and whole-file writes detach without refusing. Commenting needs `comment` access. On a spreadsheet (`xlsx`, `ods`) a comment can instead anchor to a sheet node and an A1 cell range, `cells: "B2:D9"` (or one cell, `B2`; columns up to `XFD`, rows up to 1 048 576, the start at the top-left). The range is positional: edits to the cells never move or detach it, and it detaches, losing its range and keeping its node, only when the sheet is deleted. It is refused as `invalid_params` on a node that is not a sheet and beside a quote, `nth` or a cursor range. A comment may also carry a range, two cursors of the live document's CRDT engine that core stores opaquely and the editor resolves, so the highlight follows concurrent edits, and may mention users by id, each of whom receives `document.comment.mentioned`. A mentioned user must be an active person, not a service account. One who holds no access to the document is granted `comment` in the same statement, which needs the author to hold `share`; otherwise the comment is refused. An agent's mention grants only where the agent access policy allows the mention-grant capability, and is otherwise refused as `agent_forbidden`. An author who mentions themselves is notified only when that mention's `mention_options` attention is `agent`, a hand-off to their own agent: the mention lands in their inbox at `agent` and they receive `document.comment.mentioned`; a self-mention at `human` or `silent` attention, or with none chosen, is not delivered. Resolving a comment (`comment` access) records who resolved it and when; resolving it again keeps the first resolution. Reopening a resolved comment, its own action with the same access, clears the resolution, records `reopened_at` and `reopened_by`, emits `document.comment.reopened` and records a `document.comment.reopened` brain fact, which stales the facts built on the comment; reopening an open comment returns it unchanged and emits nothing. Its author can edit the body and mentions (`document.comment.updated`); the author, or anyone who may share the document, can delete it (`document.comment.deleted`), which removes it from listings and anchor checks. Every comment event is also published on the document's live channel. `GET /api/v1/documents/{id}/export/docx` returns a `docx` document's head with its open comments as native Word comments.

**Lifecycle.** A trashed document leaves listings, and reads, edits and shares refuse it as `trashed`; only a caller who could reach it learns it is trashed. Trashing and untrashing are the owner's. A document untrashed into a deleted folder lands at the root, and a name taken in the meantime gains the first free ` (restored)`, ` (restored 2)`, … suffix; a copy without a name takes the first free ` (copy)`, ` (copy 2)`, … name in its folder. Trashed documents are deleted, with their revisions, after the retention period. Transferring ownership is the owner's, and the previous owner keeps `edit`.

**Results.** A result is a one-line summary plus structured content, sent once. Its `_meta` carries only `io.systemprompt/execution` with the `artifact_id` and `mcp_execution_id` a client correlates on. A one-op edit stays under 400 bytes and a three-revision history under 800 bytes on the full wire. Outputs are terse by default; `verbose: true` on a read, edit, history or list adds `document://<document_id>@<revision_id>` URIs, content hashes, each node id's positional path and the revision attribution. A write acknowledges the lines it changed or created, so the next edit anchors on them without a read; a write landed on a moved head says `merged`, and a replayed `op_id` says `replayed`.

**Refusals.** A refused call is a tool result with `isError: true`. Its structured content carries a stable `code` and the detail the failure knows. The text names what to do next. The HTTP API answers in the same vocabulary, with the code as `error_key` and the same detail under `detail` (see [Errors](#errors)). A server-side failure (storage, database, authz hook, codec worker) is not a refusal: it is a protocol error with a fixed message, and its cause is logged.

There are 29 codes (`RefusalCode::ALL` in `crates/app/documents/src/refusal/code.rs`). `documents_guide` explains each as `refusal.<code>`.

| Code | HTTP | Meaning | Detail carried |
|---|---|---|---|
| `stale_base` | 409 | The base is no longer the head. | `head_revision`, `head_content_sha256`, `base_revision`, `written_by`, `actor_kind`, `at` |
| `guard_mismatch` | 409 | A touched node changed since it was read. | `head_revision`, `node`, `hash`, `current_text` |
| `find_none` | 409 for a node quote, 400 for an `old_str` quote | A quote matched no place, or more than one. | `matches` |
| `unsupported_op` | 400 | The format does not take the operation or node kind. | `accepted_kinds` |
| `unsupported_format` | 400 | No codec handles the format, or no rendition exists for it. | |
| `template_failed` | 422 | The template could not be instantiated. | |
| `forbidden` | 403 | The caller lacks the access the action needs, or a share would lower a grant above the caller's level. | `owner` (to holders of some level), `existing_level` |
| `not_found` | 404; 409 for a node id | The document, folder, revision, comment or node does not exist, or the caller holds no level on it. | `can_request` when access requests are on |
| `trashed` | 404 | The document is in the trash. | `trashed: true` |
| `locked` | 423 | Another holder has the lock. | |
| `folder_not_empty` | 409 | The folder still holds documents or folders. | |
| `anchors_affected` | 409 | The edit removes text comments are anchored to. | `comments` |
| `proposal_conflict` | 409 | The proposal no longer applies at the head. | `head_revision`, `node`, `current_text` |
| `proposal_closed` | 409 | The proposal was already reviewed or superseded. | |
| `invalid_params` | 400; 422 for a document that cannot be parsed | The call is malformed: a bad name, move, listing cursor, comment, awareness state, subject kind, or an `own` grant. | |
| `unknown_subject` | 400 | No active user, catalogued role or listed dimension value has that id. | |
| `too_large` | 413 | The call exceeds an input limit, or a PDF rendering exceeds `limits.pdfPages`. | |
| `integrity_mismatch` | 422 | Uploaded bytes do not hash to the declared hash. | |
| `op_id_mismatch` | 409 | The op id was used for a different request. | |
| `self_review` | 403 | The reviewer proposed it. | |
| `agent_forbidden` | 403 | An agent acting for the user is stopped by the document's agent cap, or by a rule agents meet on any cap (share, mention-grant, trash, move or transfer, restore, whole-file replace) that the agent access policy does not lift. | `owner` |
| `agent_suggest_only` | 403 | The agent cap is `suggest`: write the change as a proposal. | |
| `agent_rate_limited` | 429 | The user's agents passed `limits.agentEditsPerHour`. | |
| `cursor_reset` | 410 | The Drive change feed cursor is not a feed position; read the manifest again and continue from its cursor. | |
| `access_request_open` | 409 | The caller already has an open request on the document. | |
| `access_request_not_needed` | 400 | The caller already holds a level on the document. | |
| `access_request_closed` | 409 | The request was already granted or declined. | |
| `name_taken` | 409 | The folder already holds a document of that name. | |
| `unknown_context` | 422 | The `context_id` or `x-context-id` is not a conversation the caller owns; an unknown id and another user's get the same answer, and nothing is written. | |

The detail object (`Refusal`) has the optional fields `head_revision`, `head_content_sha256`, `base_revision`, `written_by`, `actor_kind`, `at`, `node`, `hash`, `current_text`, `matches`, `accepted_kinds`, `owner`, `existing_level`, `trashed` and `comments`; absent fields are omitted.

**Proposals.** An edit either lands on the head or is written as a proposal: a revision whose parent is its base and which never becomes the head on its own. `documents_edit` and `POST /edits` take `mode: land | propose`. Without a mode, a caller holding `comment` but not `edit` access proposes, an agent proposes in a folder whose agent edit policy is `propose` (set on the folder or inherited from any folder above it; the root is `direct`), and everyone else lands. `mode: land` needs `edit` access, and an agent's `mode: land` in a `propose` folder is refused as `forbidden` with the policy named, since the folder policy outranks the request. The acknowledgement carries the `proposal_id`, the proposed revision and its lines against the base. A newer proposal from the same proposer on the same document supersedes the open one.

Accepting needs `edit` access, and nobody accepts their own proposal (`self_review`). When the head is still the proposal's base, the proposed revision becomes the head by compare-and-swap and keeps the proposer as its author. When the head has moved, the proposal's operations are applied again on the head under the same node guards as any edit, as a revision by the reviewer on behalf of the proposer; a node the proposal touches that changed in between refuses as `proposal_conflict` with its current text, and the proposal stays open. The landing transaction records the landed revision on the proposal, so an accepted proposal always names its revision; an accept interrupted before it landed is reopened by the presence sweep after five minutes. Rejecting records the reviewer and note. Every transition emits `document.proposal.opened`, `accepted`, `rejected` or `superseded` to the owner, present users and the proposer. Moving a document to the trash rejects its open proposals.

**Export.** `native` as a URL works for every format, and `html` as a preview works for every format. `md` or `html` as a URL is offered only for a document already in that format. `pdf` as a URL works for every format: the link serves the revision rendered to A4 PDF by core's own renderer, with no external binary, subprocess or network call. Docx, odt, Markdown and HTML render from the rich text model, so bold, italic, underline, strike, colour, highlight, links (clickable; http, https and mailto only), headings, numbered and task lists, quotes, callouts, code, tables with a header row and cell shading, and the images the revision itself holds (PNG and JPEG) survive; a remote image, or a GIF or WebP, shows its alt text and is never fetched. Sheets render as one section per sheet with a grid of the used range (row numbers, column letters, shown values, no cell colours), and decks as one page per slide with title and body text, without slide layout or pictures: clean, not pixel-identical. Page size is always A4, and a document's own fonts, font sizes, headers and footers, merged cells and column widths are not reproduced. Text is drawn in subset embedded DejaVu fonts with a ToUnicode map, so it can be selected and searched, and covers Latin, Greek and Cyrillic. There is no text shaping and no CJK font: right-to-left and complex scripts are not laid out correctly, and a character outside the fonts is drawn as a visible replacement mark (U+FFFD). The PDF title is the document name, the subject names the revision, the producer is `systemprompt`, the creation date is the revision's, and each page carries the name and a `Page N of M` footer; the same revision always renders to the same bytes. A rendering longer than `limits.pdfPages` is refused as `too_large`, and `pdf` as a preview is refused as `unsupported_format`.

Core contributes the handlers as the `documents` toolset, which an MCP server lists under `toolsets:` ([MCP toolsets](guides/mcp-toolsets.md)); the `DocumentsMcpTools` library stays public for a server binary that composes them by hand.

## HTTP API

Routes mount under `/api/v1/documents` and `/api/v1/document-folders` with user authentication.

| Route | Purpose |
|---|---|
| `GET`, `POST /api/v1/documents` | List by `scope` (`folder`, `shared`, `mine`, `recent`, `context`), `folder`, `context_id` (required with `context`; a conversation the caller does not own and an unknown one are both `422 unknown_context`), `query` and `sort` (`name`, `updated`, `recent`), with each document's `size_bytes` and `my_access`; create from a template, or import by multipart upload. |
| `GET`, `HEAD`, `PATCH`, `DELETE /api/v1/documents/{id}` | Metadata, rename and move, and trash. The `ETag` is the quoted head revision id; the head's content hash is in `x-document-content-sha256`. |
| `POST /api/v1/documents/{id}/untrash`, `/copy` | Bring back from the trash; copy into a new document. |
| `GET /api/v1/documents/{id}/read` | The `documents_read` views, assembled by the same code: `view=outline`, `text`, `range` (`from_node`, `to_node`), `cells` (`sheet`, `cells`), `changes` (`since_revision`), `node` (`node_id`), `search` (`text`) or `meta`, at `revision_id` or the head; `verbose=true` as on the tool. |
| `POST /api/v1/documents/held-writes/check` | Whether a Drive write that is held for its owner's approval would be allowed, asked before the owner is. The body is the write; `204` means allowed, any other answer is the write's own refusal (`agent_forbidden`, or `404` for a document the caller cannot read). It opens no hold and spends no allow. |
| `GET`, `POST /api/v1/documents/{id}/comments`, `POST /api/v1/documents/{id}/comments/{comment_id}/resolve`, `POST /api/v1/documents/{id}/comments/{comment_id}/reopen` | Comment threads. A new comment takes `mentions` and `mention_options: [{user_id, attention}]` as on `documents_comment`. |
| `PATCH`, `DELETE /api/v1/documents/{id}/comments/{comment_id}` | Edit a comment's body and mentions (its author), or delete it. |
| `GET /api/v1/documents/{id}/export/docx` | The head revision with open comments as native `w:comment`s. |
| `GET /api/v1/documents/{id}/access` | Owner, grants with display names, inherited grants with `inherited_from`, the caller's level, open access requests for holders of `share`, and with `?history=true` the grant audit log. |
| `POST /api/v1/documents/{id}/transfer`, `DELETE /api/v1/documents/{id}/grants/all` | Ownership transfer; revoke every grant. |
| `GET /api/v1/documents/subject-kinds` | The grant subject kinds this installation accepts. |
| `GET /api/v1/documents/subjects` | Subject search by `kind`, `q` (word prefixes for users, a prefix otherwise) and `limit` (at most 20). |
| `GET /api/v1/documents/people` | The people a caller can mention or share with, from the same directory and with the same fields as `documents_people`: `{people: [{user_id, name, email, access?}]}`. Exactly one of `query` (active people matched word by word as in subject search, so `andres molina` finds Andrés Molina Gálvez; `limit` default 10, at most 20; an empty query is `invalid_params`) or `ids` (comma-separated user ids, at most 20 distinct, more is `invalid_params`; unknown, inactive and service accounts are absent). `document_id` adds each person's level there and needs `comment` on it. `email` is returned as the directory provides it. |
| `POST /api/v1/documents/{id}/access-requests`, `POST /api/v1/documents/{id}/access-requests/{rid}/grant`, `/decline` | Request access; answer a request (needs `share`). |
| `GET`, `PUT /api/v1/documents/{id}/content` | Download with range and conditional support (`ETag` is the quoted revision id, the content hash is in `x-document-content-sha256`); `?format=pdf` serves the revision rendered as PDF (`application/pdf`, whole body, the rendering's hash as `ETag`, the document name with a `.pdf` extension in `Content-Disposition`). Replace the bytes with `If-Match: "<revision_id>"` (any other form is `400` `invalid_if_match`); a stale base merges as described above or returns `409` with the head and base. `?op_id=` makes the write idempotent. |
| `POST /api/v1/documents/{id}/edits` | Structured edit operations, with an optional base revision, `op_id`, `answering`, `allow_detach` and `mode` (`land` or `propose`). A proposal answers `201` with the proposal and its revision. |
| `GET /api/v1/documents/{id}/proposals` | Proposals, newest first; `?status=` filters. |
| `GET /api/v1/documents/{id}/proposals/{pid}` | One proposal and the lines it changes against its base, in the changes-view form. |
| `POST /api/v1/documents/{id}/proposals/{pid}/accept`, `/reject` | Review with an optional `note`. Accept answers the landed revision and whether it was rebased. |
| `GET /api/v1/documents/{id}/revisions` | Revision history. |
| `GET /api/v1/documents/{id}/projection`, `/preview` | Node projection and HTML preview. |
| `GET /api/v1/documents/{id}/rendered` | An HTML document's stored bytes, inline and sandboxed, as its author designed it. |
| `GET`, `POST`, `DELETE /api/v1/documents/{id}/grants` | Grants; `POST` takes an optional `message`. |
| `GET`, `POST /api/v1/documents/{id}/public-links`, `DELETE /api/v1/documents/{id}/public-links/{link_id}` | Read-only public links. See [Sharing outside the instance](#sharing-outside-the-instance). |
| `GET`, `POST /api/v1/documents/{id}/invites`, `DELETE /api/v1/documents/{id}/invites/{invite_id}`, `POST /api/v1/documents/invites/claim` | Invites to an email outside the instance, and the invitee's claim. |
| `GET`, `POST /s/{token}` | The anonymous open of a public link or an invite's link, with no session. |
| `GET`, `POST`, `DELETE /api/v1/document-folders/{id}/grants`, `GET /api/v1/document-folders/{id}/access` | Folder grants and access, in the same shapes as a document's. |
| `PUT`, `GET /api/v1/documents/{id}/presence` | Presence beacons. |
| `POST`, `DELETE /api/v1/documents/{id}/lock` | Lease lock. |
| `GET`, `POST /api/v1/document-folders`, `PATCH`, `DELETE /api/v1/document-folders/{id}` | Folders: list, create, rename, move, and set `agent_edit_policy` (`direct` or `propose`, needs `share` access); delete, with `?recursive=true` for a folder that still has content (otherwise `folder_not_empty`). |
| `GET /api/v1/documents/{id}/live`, `POST /api/v1/documents/{id}/collab/awareness` | The document's live channel and awareness state. See [Live channel and awareness](#live-channel-and-awareness). |

With the `files-collab` facade feature (part of `reference`), four further routes co-edit HTML and Markdown documents live. See [Live co-editing](#live-co-editing).

A write records the request's session, trace and task, the agent and OAuth client of its token, and the conversation named by an `x-context-id` header. The header must name a conversation the caller owns (or the context derived from the caller's session); an unknown id and another user's are both refused as `422 unknown_context` and nothing is written. `POST /api/v1/documents` (JSON or multipart, as a `message` part) and `POST /api/v1/documents/import` take an optional `message`, stored on the first revision. `GET /api/v1/documents/{id}/revisions` answers each revision's `context_id`, `agent_name` and `client_id`, and `context_name` when the caller owns that conversation; comment listings carry `via_agent`, `context_id`, `client_id` and the owner-only `context_name` the same way. A merged write answers `merged_from`, and a replayed `op_id` answers the stored response with `replayed: true`.

### Errors

A refused request answers the common error envelope ([reference/http-api.md](reference/http-api.md)) with the refusal code of the MCP tools as its `error_key` and the same typed detail under `detail`, so one client handles both surfaces. A server-side failure answers a fixed message; its cause is logged, never returned. When the install enables access requests, a signed-in caller's `not_found` on an existing document also carries `can_request: true` under `detail`.

| Status | Codes |
|---|---|
| `409` | `stale_base`, `guard_mismatch`, `anchors_affected`, `find_none`, `proposal_conflict`, `proposal_closed`, `folder_not_empty`, `op_id_mismatch`, `access_request_open`, `access_request_closed`, `name_taken`, and `not_found` for a node id |
| `403` | `forbidden`, `self_review` |
| `503` | `collab_engine_unavailable` (a live session route with `files-collab` and no engine) |
| `404` | `not_found`, `trashed` |
| `413` | `too_large` |
| `422` | `integrity_mismatch`, `template_failed`, `unknown_context`, and `invalid_params` for a document that cannot be parsed |
| `423` | `locked` (a held lock also names the `lock` under `detail`) |
| `400` | `invalid_params`, `unsupported_op`, `unsupported_format`, `unknown_subject`, `access_request_not_needed`, `find_none` for an `old_str` quote |

## Live co-editing

HTML and Markdown documents can be edited by several people at once. A session holds the document as core's `RichText` model (`systemprompt_files::documents::model`): an ordered list of blocks, each with a stable `id`, a `type` (`paragraph`, `heading` 1–6, `list_item` with `level` and `ordered`, `quote`, `code`, `table` of cells that are themselves `RichText`, `image`, `divider`, `page_break`, or `raw` for native markup the model does not own) and text carrying `bold`, `italic`, `underline`, `strike`, `code`, `link`, `color`, `highlight` and `comment` marks over Unicode scalar offsets. HTML is read from the inner markup of `<body>` (the whole document when it has no `<body>`) and Markdown from the full text; element types the model does not own are kept verbatim as `raw` blocks, so they survive every checkpoint. `rich_text_schema()` returns the model's JSON Schema. The model is held by the installation's document engine, the Loro engine (`systemprompt_files::documents::engine::loro`, [Loro](https://loro.dev)) behind the facade's `files-collab-loro` feature: a movable list named `blocks` of maps (`id`, `kind` as JSON, `text` as rich text), with the mark expansion of `systemprompt_files::documents::engine::loro::rich::TEXT_STYLES`, which every client must configure. With the `files-office` feature, `docx` and `odt` documents are co-edited too: each top-level paragraph of the body is a block (headings from `HeadingN`/`Title` styles or `text:h`, list items from `w:numPr`; in `docx` the runs' bold, italic and underline are marks), while tables, paragraphs holding a drawing or note, and every other top-level element are `raw` blocks. A checkpoint writes an unchanged block as its original bytes and generates only new or edited paragraphs, keeps every byte between blocks, and rewrites only `word/document.xml` or `content.xml`, so every other package part is byte-identical. Spreadsheets and decks are not co-edited and answer `400`. With `files-collab` and no engine, every session route answers `503` with `collab_engine_unavailable`.

| Route | Body | Response |
|---|---|---|
| `POST /api/v1/documents/{id}/collab/join` | `{"mode": "edit" \| "comment" \| "view"}` | `{protocol, session_id, snapshot_b64, vv, seq, head_revision, engine, wire_version, model, model_version, level}` |
| `POST /api/v1/documents/{id}/collab/updates` | `{session_id, vv?, update_b64}`, or raw bytes with `Content-Type: application/octet-stream` and `?session_id=…&vv=…` | `{seq, vv, missing_b64?}` |
| `POST /api/v1/documents/{id}/collab/leave` | `{session_id}` | `{closed, checkpoint, checkpoint_revision, head_revision?, proposal_id?}` |
| `POST /api/v1/documents/{id}/collab/cursor` | `{session_id, cursor}` | `204` |

Binary values are standard base64: `snapshot_b64` is a Loro snapshot, `update_b64` a Loro update, `vv` a Loro version vector. `edit` needs edit access, `comment` comment access and `view` view access; join answers protocol `2`, the engine and `wire_version` the client must speak, the `model` (`rich_text`) and its `model_version`, and the caller's access `level`. Updates are accepted only from a user who joined in edit or comment mode (`403` otherwise). Each update is applied to a fork of the server's own copy and the result is checked before it is logged: block, mark and link-scheme allowlists, size and nesting limits, unique block ids, `raw` blocks that only the server may author, and the caller's level — a comment-level caller may change comment marks and nothing else. A refused update answers `400` with `update_rejected` and a `reason` (`too_large`, `bad_block_id`, `bad_block`, `bad_mark`, `raw_block_changed`, `beyond_access_level`); it is never logged or broadcast, and the client resyncs from a fresh join. An update for a session that is no longer open answers `409`, and the client joins again. When the posted `vv` lacks changes the server holds, `missing_b64` carries them.

A document has at most one open edit session. Every accepted update is logged with a sequence number and sent as a `document.collab.update` event (`document_id`, `edit_session_id`, `seq`, `update_b64`, `author_id`) on the AG-UI stream of each user present on the document; there is no separate stream. Sequence numbers are per session, consecutive and assigned in commit order, starting after the `seq` returned by join; a client that receives an event whose `seq` skips one joins again and imports the new snapshot. An update is logged before any replica applies it, so a refused or failed update changes nothing. Every replica opens a session from its stored snapshot, and a new session's first snapshot is the seed of its base revision, recorded once, so all replicas hold the same engine state; a replica that falls behind a snapshot taken elsewhere reopens it before importing later updates. One replica at a time checkpoints a session, under a lease on the session row, from the checkpoint base the row records. When the last editor leaves, the session is settled and closed only if no update was logged after the settled body; otherwise it is settled again, and after three attempts it stays open for the `document_collab_reaper` job. A settled body that conflicts with the head lands as a proposal, the head is written into the live model and becomes the checkpoint base, and the session closes. Joins and cursor moves send `document.presence`, with `cursor` when one was posted.

### Live channel and awareness

Beside the AG-UI stream, every document has its own server-sent-events channel, `GET /api/v1/documents/{id}/live`, mounted whenever the store is on and gated on `view` access. It opens with `document.live.ready` (`document_id`, the open `edit_session_id` if any, and the number of frames `replayed`) and the awareness states still alive, then carries every event published on the document: collab updates, awareness, comments, revisions, locks and presence. Each collab update's SSE id is `<session>:<seq>`; a client that reconnects with that `Last-Event-ID` header (or `?last_event_id=`) first receives the updates it missed, or a `document.live.resync` (`session_changed`, `updates_compacted` or `lagged`) asking it to re-join and load a fresh snapshot. Access is re-checked every 30 seconds; a caller whose access was revoked receives `document.live.closed` and the stream ends.

`POST /api/v1/documents/{id}/collab/awareness` publishes a participant's state: `color` (a CSS colour of at most 32 characters), `mode` (`viewing`, `editing` or `commenting`), an optional `cursor`, up to 16 `selection` ranges, an optional `viewport` and the `session_id` it belongs to. `editing` needs edit access, the others view access; a malformed state is refused as `invalid_params`. The state is stored on the caller's presence row for `presenceTtlSecs` and sent as `document.awareness` (`user_id`, `display_name`, `state`, `expires_at`) to everyone on the channel; the response says whether it was `published` and when it `expires_at`.

The server stores a snapshot 30 seconds after the first unsaved update or after 200 updates, and commits the body as a revision with origin `edit_session` after 2 minutes of activity and when the last editor leaves, which also closes the session. Checkpoints are attributed to the session's last editor; a viewer leaving never commits. `checkpoint` on leave is `unchanged`, `committed` (with `checkpoint_revision`) or `conflict` (with `head_revision`). On `conflict` the live body is kept as a proposal by the last editor (`proposal_id`), the live model is reset to the head and the session closes, so the same body is never proposed twice. Moving a document to the trash commits its live body the same way, closes its edit session and clears its locks and presence. For HTML the revision keeps the document around `<body>` from the revision the checkpoint is based on. A checkpoint that the revision engine merges with writes made outside the session re-imports the merged document, carries the live block ids over to the matching blocks, and writes it back into the live model. A session with no edits never commits: a checkpoint compares the materialised model with the materialised import of its base, so the normalisation a re-render applies is not mistaken for an edit. A session opened before the model existed still holds a flat `body` text and checkpoints as before.

### Extension pages

The host seeds `DocumentsHandlesSlot` (`systemprompt_files::documents`) into the kernel state and binds it once the document store is built. A route set that serves a document page takes the slot in its `FromState` state (`r.get::<DocumentsHandlesSlot>()`), reads `DocumentsHandles::service` per request and authorizes the request through the service before rendering. A read before the host binds the slot fails with `DocumentsUnbound`; with `files.documents.enabled` off, `service` is `None`.

## Browser clients

Core ships no browser UI and no browser client library. Pages, editors, panels, styles and the JavaScript that drives them belong to the host extension, which builds them on the HTTP API above and the document event stream: the AG-UI stream (`/api/v1/stream/agui`) for `document.*` events, and the per-document live channel (`GET /api/v1/documents/{id}/live`) for co-editing. A host that wants a browser client writes it against those routes.

Every edit carries a caller-stable `op_id`, so a retried request replays its first acknowledgement. All subscribers on a page should share one AG-UI stream, because each user may hold at most ten streams. A live-session editor vendors its own CRDT client at the engine's wire version and speaks the collab routes above.

### First-party desktop UI

A desktop UI can act as the person on the document routes without the browser cookie. The operator opts a client in with `person_ui: true` on its entry in `services/identity/*.yaml`; dynamic client registration, the CLI and the bridge can never set it. Such a client must be public (no `secret_key`), declare only the `authorization_code` and `refresh_token` grants, and redirect only to an IP loopback `http` URI or a private-use (reverse-DNS) scheme, as RFC 8252 describes. It cannot be the web, bridge or CLI client.

The client signs the person in with the standard authorization-code + PKCE flow in the system browser. The token endpoint then issues a UI session: an access token with exactly the `ui` audience and the `ui_session` claim, valid for `security.ui_session.access_ttl_secs` (300 seconds by default), whose `auth_time` is the sign-in. Refreshing it keeps that `auth_time`, and the session ends `security.ui_session.absolute_secs` (12 hours by default) after the sign-in whatever the refreshes. Nothing else mints a UI session: not a PAT, a device key, the bridge exchange, token exchange or client credentials.

A device link can carry the same sign-in, so a desktop app that links a device asks the person to sign in once. The client adds its `client_id`, `redirect_uri`, `scope` and an S256 `code_challenge` to the device-link request; the approving page hands them, with the time the person signed in to that browser, to `issue_device_link_code`, which refuses anything but a declared `person_ui` client, a registered redirect, an S256 challenge and a scope the client declares. `POST /v1/auth/bridge/session-pat` then answers with the device key and a `ui_code`: an authorization code the client redeems at the token endpoint with its PKCE verifier, exactly as it would redeem a code from `/authorize`. The verifier never leaves the client, so the device key, which an agent harness also holds, opens no UI session on its own. The session's `auth_time` is the browser sign-in, and its refresh is refused, and its refresh tokens revoked, once the device key it was issued with is revoked or expires. A refresh of such a session must present that device key in the form field `device_pat`; a refresh without it, or with another key, is refused and consumes nothing. A UI caller that revokes a refresh token ends its whole refresh-token family, and may revoke only a refresh token whose family holds its own bearer session, or its own bearer access token. Both discovery documents and `GET /api/v1` advertise this as `device_link_ui_session_supported`.

Only `/api/v1/documents`, `/api/v1/document-folders` and `/api/v1/uploads` accept the `ui` audience; MCP, the gateway, A2A, the bridge stream and every other route answer `401`. The token must arrive in the `Authorization` header; sent as the session cookie it is refused `401`. On the document routes it runs as the person, not as an agent.

Sharing (creating or revoking grants, revoking all, granting an access request), transfer, deleting a document or folder and setting an agent cap need a recent sign-in. When the UI session's `auth_time` is older than `security.ui_session.step_up_max_age_secs` (600 seconds by default), those routes answer `401` with `WWW-Authenticate: Bearer error="insufficient_user_authentication", max_age=<that window>` (RFC 9470), and the client sends the person through the sign-in again. The three lifetimes are profile fields with those defaults and validated bounds ([reference/configuration.md § security.ui_session](reference/configuration.md#securityui_session)); the session does not slide, and a client reads the values in force from the `ui_session` block of either OAuth discovery document or of `GET /api/v1`.

## Bridge Drive sync

The bridge keeps `~/<workspace>/Drive` in step with the store. It talks to six endpoints under `/v1/bridge/drive/`, authenticated like the bridge heartbeat.

| Endpoint | Purpose |
|---|---|
| `GET manifest` | Every document the user can view, with head revision and hash. |
| `GET changes?since=` | Revisions, trashes, restores, renames and moves since a keyset cursor, in one ordered stream. |
| `GET blob/{sha256}` | Bytes by hash. The bridge verifies the hash before it writes. |
| `POST commit` | Multipart metadata and bytes with `If-Match` set to the base revision. Returns the new revision, the merged revision and its hash when the upload landed on a newer head, or a conflict naming the head. |
| `PUT presence` | Editing beacons. |
| `GET proposals` | Open proposals on the user's documents and the user's own open proposals. |

Behaviour:

- A watcher debounces local writes by 1.5 seconds, ignores dot files, `~$` lock files, backup `~` files and `.tmp` or `.crdownload` partials, and commits the file as a revision.
- A pull loop polls the change feed every 20 seconds, or sooner when a `document.drive.changed` event arrives on the bridge stream. Remote bytes are hash-verified and written atomically.
- A merged upload is recorded against the uploaded bytes, and the next pull writes the merged content.
- A conflicting local edit is renamed to `<name> (conflict from <host>).<ext>` and the head is pulled, so neither version is lost.
- A document trashed remotely, alone or with its folder, moves into `Drive/.trash/<timestamp>/`. A restored document is pulled again at the path it returned to. A local deletion is not propagated.
- A document renamed or moved to another folder remotely is moved to its new path, with its sync state. A folder rename or move reaches the device when it next reconciles against the manifest.
- The local file is hashed again just before a downloaded head replaces it. An edit made while the blob was downloading is kept as a conflict sibling.
- Presence is reported from file activity and from agent tool calls that touch a path inside the Drive folder.
- A `document.proposal.opened` event on the bridge stream raises a desktop notification, and so does a `document.shared` event whose `recipient_user_id` is the device user, naming the document, the sharer and the share message when there is one.
- Each sync refreshes the open proposals, which `bridge drive status` lists with the documents shared with the user that the folder has not synced yet.
- Status shows in the tray, the GUI and `bridge drive status|sync|conflicts`. The `[drive] enabled` setting turns the loop off.

## Configuration

### Enabling

The store is off by default. While it is off, every `/api/v1/documents`, `/api/v1/document-folders` and `/v1/bridge/drive/` path answers `404`, the folder reconcile at boot and both background jobs do nothing, and an MCP server that composes the document tools refuses to start. Turn it on in `services/config/files.yaml`:

```yaml
files:
  documents:
    enabled: true
```

Two further switches follow from it. An installation's MCP server declaration (`services/mcp/<name>.yaml` `enabled:`) decides whether the document tools are served to agents. The bridge `[drive] enabled` setting decides whether a device syncs its Drive folder. A bridge that meets a server with the store off shows Drive as disabled, with no error, and checks again on its normal cadence.

The root discovery document (`GET /api/v1`) always carries `endpoints.documents`, so a client need not probe for a `404`. With the store off it is `{"enabled": false}`. With it on it also names the `href`, `folders` and `uploads` route URLs and the `limits` a client sizes its uploads by: `maxUploadBytes`, `inlineMaxBytes` (`uploads.inlineMaxBytes`) and `uploadPartBytes` (`uploads.partSizeBytes`), and `renderedHtml` (`scripts`, `remoteOrigins`, `agentAuthored: {scripts, remoteOrigins}`), the policy `/rendered` serves pages under.

### Keys

The store reads the `files.documents` section of `<services>/config/files.yaml`.

| Key | Default | Bounds | Meaning |
|---|---|---|---|
| `enabled` | `false` | | Mounts the routes and runs the jobs. |
| `maxUploadBytes` | 64 MiB | 1 MiB to 2 GiB | Largest accepted document body. |
| `blobGcGraceHours` | 24 | at least 1 | Age before an unreferenced blob can be deleted. |
| `presenceTtlSecs` | 90 | at least 1 | How long a presence beacon stays valid. |
| `trashRetentionDays` | 30 | at least 1 | How long a trashed document is kept before it is deleted. |
| `search.textConfig` | `simple` | a lowercase Postgres identifier, optionally schema-qualified, naming an installed text-search configuration | The configuration the search index is built with and every search query is parsed with (`english` stems words, `simple` matches them as typed). Each index row records the configuration it was built with and a search reads only rows built with the configured one; after a change, `document_text_reconfigure` rebuilds the other rows from their stored text, and until then they are absent from search. The server checks at boot that the database has the named configuration and refuses to start, naming the key, when it does not. |
| `accessRequests` | `false` | | Lets a signed-in user with no level request access, and adds `can_request: true` to their `not_found` refusals. |
| `externalSharing.publicLinks` | `false` | | Allows read-only public links (see [Sharing outside the instance](#sharing-outside-the-instance)). |
| `externalSharing.invites` | `false` | | Allows invites to an email outside the instance. |
| `externalSharing.denyFormats` | `[]` | document formats | Formats never shared outside the instance (`html`, `docx`, ...). |
| `externalSharing.denyFolders` | `[]` | folder ids | Folders whose whole subtree is never shared outside the instance. |
| `externalSharing.maxLinkDays` | 30 | 1 to 365 | Lifetime of a link or invite, and the ceiling on a requested `days`. |
| `renderedHtml.scripts` | `false` | | Lets a rendered HTML document no agent has written run its scripts inside its sandbox. |
| `renderedHtml.remoteOrigins` | `[]` | `https` origins only | Origins (`https://cdn.example.com`, no path, query, fragment, userinfo or wildcard, written lowercase as their own origin) a rendered HTML document no agent has written may load styles, images, fonts and media from (and scripts, with `scripts` on). Any other entry is refused when the profile loads. |
| `renderedHtml.agentAuthored.scripts` | `false` | not wider than `scripts` | The same switch for a document that carries agent content. |
| `renderedHtml.agentAuthored.remoteOrigins` | `[]` | a subset of `remoteOrigins` | The same list for a document that carries agent content. A tier wider than the top level is refused when the profile loads. |
| `limits.maxOpsPerCall` | 200 | 1 to 10,000 | Edit operations in one call. |
| `limits.maxOpTextBytes` | 1 MiB | 1 KiB to 64 MiB | Text one operation carries. |
| `limits.maxMarkdownBytes` | 1 MiB | 1 KiB to 64 MiB | Markdown, HTML or whole-document text one operation carries. |
| `limits.maxCommentBytes` | 16 KiB | 256 B to 1 MiB | A comment body. |
| `limits.maxCollabUpdateBytes` | 4 MiB | 1 KiB to 64 MiB | One live co-editing update. |
| `limits.maxCursorBytes` | 4 KiB | 256 B to 64 KiB | One editor cursor payload. |
| `limits.pdfPages` | 500 | 1 to 5,000 | Pages a PDF export may run to; a longer rendering is refused as `too_large`. |
| `limits.agentEditsPerHour` | 600 | 1 to 1,000,000 | Edit operations a user's agents may make per hour, per replica; more are refused as `agent_rate_limited`. |
| `limits.maxPackagePartBytes` | 64 MiB | 1 MiB to 256 MiB | Bytes one part of an Office zip package may inflate to. |
| `limits.maxPackageInflatedBytes` | 256 MiB | 1 MiB to 1 GiB | Bytes all parts of an Office zip package may inflate to together. |
| `limits.maxPackageParts` | 4,096 | 16 to 65,536 | Entries an Office zip package may list. |

Config validation rejects values outside the bounds.

## Background jobs

| Job | Schedule | Behaviour |
|---|---|---|
| `document_blob_gc` | daily (03:15) | Deletes blobs that no revision or edit-session snapshot references and that are older than the grace period, in batches of 500. |
| `document_presence_sweep` | every 60 seconds | Removes expired presence rows, grants past their `valid_until` (with the named user's presence on that document, and an `expired` audit row) and write acknowledgements older than seven days, and reopens accepted proposals that have not landed after five minutes. |
| `document_collab_update_sweep` | every 5 minutes | Deletes the update log of closed edit sessions. |
| `document_collab_reaper` | every 60 seconds | With `files-collab`, settles and closes up to 50 edit sessions idle for 10 minutes with no web presence and no checkpoint in progress, as the last editor the running replica saw or else the document owner; a session whose document is gone or trashed is closed without a checkpoint. |
| `document_node_ids_backfill` | every 10 minutes, once per release | Mints stable node ids for revisions written before ids existed, oldest first so a child carries its parent's ids. Reads never mint: until then such a revision refuses `not_found`. It runs once per release across the cluster under a release stamp. |
| `document_text_reconfigure` | every 10 minutes | Rebuilds, 200 rows a batch, the search index rows built with a text-search configuration other than `search.textConfig`, from their stored plain text. Each batch commits on its own, so an interrupted run resumes. |
| `document_trash_purge` | daily (02:45) | Deletes documents trashed longer than the retention period, with their revisions, node ids, grants and comments; the blob GC then collects their blobs. |

All run once per cluster, and return without work while the store is disabled.

## Data protection

- **Where bytes live.** Revision bytes are content-addressed blobs in the configured `FileStorage` backend (local disk, GCS or S3) under `documents/blobs/`. Encryption at rest is the backend's: bucket-level encryption on GCS and S3, disk or volume encryption for `local`. Core does not encrypt blobs itself and holds no key. Postgres holds names, paths, hashes, grants, comments, proposals, the plain-text search index of each head revision and the audit rows.
- **Who can reach bytes.** Blobs are never served by the static `/files/*` route. They are reached only through the authorised document routes, the bridge Drive routes (device bearer, the device user's grants) and a signed download link: a user JWT with audience `documents.download` and purpose `document_download:<document>@<revision>`, valid for ten minutes, that opens exactly that revision.
- **Previews.** The HTML preview is sanitised server-side (`ammonia`) and served with `Content-Security-Policy: sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:` and same-origin frame options, so a preview runs no script and loads nothing remote.
- **Rendered HTML.** `GET /{id}/rendered` serves an HTML document's stored bytes inline so the page shows as designed. The response's CSP carries `sandbox` without `allow-same-origin`, `allow-popups`, `allow-top-navigation` or `allow-forms`, plus `form-action 'none'` and `base-uri 'none'`, so the page is an opaque-origin document whether framed or opened directly: it holds no session, reads no cookie and cannot call the installation's routes, navigate the window that frames it, open a window or submit a form. By default it runs no script and loads only what the file embeds (inline styles, `data:` images, fonts and media). `renderedHtml.scripts` lets its scripts run inside that sandbox and `renderedHtml.remoteOrigins` lists the `https` origins it may load from; there is no "any `https:`" setting. A document an agent has ever written carries a sticky `agent_content` flag, set in the same transaction as the agent's revision or proposal, an accepted agent proposal (which lands as the reviewer), an agent's create, the copy of a flagged document or any revision whose bytes are a blob an agent uploaded for the same user, and never cleared. An upload records whether an agent or a person opened it, from the signed credential and never from request metadata; an upload from before that record reads as an agent's, and a person's later upload of the same bytes does not undo it, so a page an agent uploads and a person imports is flagged all the same. A client that sends an agent's page as its own request body under a person's session is the uploader core sees: the flag follows bytes an agent uploaded, not what a client was handed; such a document is served under `renderedHtml.agentAuthored`, which can only narrow the top level. **With scripts on, a page can send its own content out even with no remote origin listed**: its script can navigate its own frame to a URL that carries the content, and a frame's navigation is not something the CSP of the page can stop. A client that embeds `/rendered` must therefore block navigation of that frame (and treat every `postMessage` from it, origin `null`, as untrusted input). Remote origins add passive beacons, requests the page makes as it loads that tell the origin it was opened. Turn scripts on only where uploaders are trusted with what they upload, and leave `agentAuthored.scripts` off unless you accept that a page an agent filled with what it read elsewhere can send that out when opened. Assets addressed by a relative path do not resolve.
- **Office files.** Codecs parse and rewrite package XML. Macros, embedded objects and external links are copied as opaque package entries and are never executed or followed.
- **PDF export.** The renderer is pure Rust in-process (`pdf-writer`), embeds only its bundled fonts, draws only images the revision holds, fetches nothing and starts no subprocess.
- **Purge finality.** A purged document, revision or blob is deleted from Postgres and from the storage backend; backups and object-store versioning are the operator's.

## Retention and legal hold

- A trashed document stays recoverable for `trashRetentionDays` (default 30), then `document_trash_purge` deletes it with its revisions, node ids, grants and comments, and `document_blob_gc` collects blobs no revision references after `blobGcGraceHours`.
- Revisions on the head chain are never pruned: history is complete for the life of the document. To hold a document, keep it out of the trash, or raise `trashRetentionDays`.
- Write acknowledgements are kept seven days; the update log of a closed live session is deleted by `document_collab_update_sweep`.
- The governance trail records every document and folder authz-hook decision (`governance_decisions`), and the store's own tables record who wrote each revision and in which session, context, trace and task (`report_document_revisions`), every grant change (`report_document_sharing`) and every proposal review.

## Data-subject deletion

Document rows reference users by id without a foreign key, so a user purge removes the user's identity rows and leaves their documents, revisions, comments and grants in place; the reporting views hide rows whose author or actor no longer exists. Before purging a user, transfer the documents they own (`POST /{id}/transfer`) or trash them, and revoke the grants that name them (`DELETE /{id}/grants`); the audit log keeps the user id of past actions as a record of the action, not of the person.

## Threat model pointers

The document store's trust boundaries and controls are listed in [security/threat-model.md § Document store](security/threat-model.md#47-document-store) and [security/outbound-egress-controls.md](security/outbound-egress-controls.md). In short: Office content is parsed, never executed; previews are sanitised and sandboxed; download links are purpose-bound JWTs; PDF rendering and previews make no outbound request; and every access decision fails closed to `not_found`.

A first-party desktop UI's session is bounded, not unbreakable. Its agent harness runs as the same OS user as the UI, so it can steal the UI's refresh token unless the client keeps that token in a keychain item whose access is bound to the UI's code signature; it can also inject into the UI process, or start its own sign-in. A sign-in may be satisfied by the person's existing browser session instead of a new credential prompt: `/authorize` then shows a one-click consent page naming the client and the account, and the person must click Allow before a code is issued to a loopback or private-scheme redirect, however often they have allowed that client before. That click is the only thing between a local process that opens the UI's authorization URL and a code, so it is not removed by remembered consent. `security.authorize.silent_native_clients: true` removes it: a local process impersonating the UI then obtains a code without any visible step whenever the person's browser is signed in, and only PKCE (which binds the code to whoever started the request, the impersonator included) remains. The residual risk: a compromised machine means a compromised person for up to the session lifetime (12 hours by default), with share, transfer and trash limited to the step-up window (10 minutes by default) after each passkey ceremony. Both are `security.ui_session` profile fields; raising them widens this exposure. Revoking the refresh-token family on sign-out, rotation reuse detection and the client id on the token bound the rest.
