# The core / extension contract on `future`: findings of 2026-12-03

Written from a full review of the template's native UI workspace
(`systemprompt-template`, `extensions/ui` and `extensions/mobile`, 265k lines)
at template `665ba2a52` against core `d54c32553f`, and from bringing a
`full` instance up at that pin. Paths under "template" are relative to the
template repository; paths under "core" to this one.

## The contract

1. **Core owns the primitives.** Protocols, wire and store models, typed ids,
   client calls, business rules and their limits live in core crates.
2. **An extension extends and implements them.** Template code draws, glues a
   host to the platform and carries the brand. It consumes core's public API;
   it does not copy a core type, re-derive a core rule, or parse a core string
   to recover what core knew as data.
3. **Core is proven in a composition, not only in a throwaway workspace.** A
   core member is finished when the reference composition admits it and an
   instance boots with it, in every context that resolves providers (server,
   CLI command, MCP host).
4. **An exemption is a debt with an owner.** A `gates/*.allow` entry that
   exists because the template copied core is a breach recorded, not a breach
   closed.

## Verdict

The contract is broken in both directions on `future`.

- **Template side:** about 25 sites across the UI crates hold core's rules,
  protocol machines or types as copies. Several have already drifted from
  core. Three of the six review lanes found the same types copied twice.
- **Core side:** the DynWork port landed seven phases of members verified by
  unit tests "in throwaway workspaces" (the commit messages say so). At the
  pinned rev **no instance could start**: four independent defects, each fatal
  at boot, in members the reference composition includes. And core's
  `future` head stopped compiling for a consumer during the day.

Neither side was caught because nothing in the loop builds the template
against core and boots it. Each side's tests passed on its own.

## A. Core shipped members that never ran in a composition

All four were found by starting a `full` instance; all are fixed on `future`
(and on `pin/knowledge-conferral`, the last compiling rev plus these fixes,
which the template pins until `future` builds again).

| # | Symptom at boot | Cause | Fix |
|---|---|---|---|
| A1 | `knowledge-http mounts under reserved prefix /api/v1/admin/knowledge` | `systemprompt/src/composition/reference/mod.rs` declared the member `CoreTerms::OPTIONAL`; the privileged shape for that subtree names `CoreId::KnowledgeHttp`, so the conferral was never matched | `CoreTerms::conferred(CoreId::KnowledgeHttp)` (`ee050a9cde`) |
| A2 | `documents failed to provide LivePages … no ServicesState dependency`, in every command and the server | `crates/app/documents/src/provides.rs` read `ServicesState`, a seed the kernel seals only after providers resolve | read `ServicesView`, as every sibling provider does (`ed07481182`) |
| A3 | MCP server process exits: `relay-http failed to provide RelayHttpState … no TokenAuthority` | `crates/entry/relay/src/extension.rs` required the token authority in a context (the MCP host) that serves no HTTP | withhold the state there (`2fab1e4154`) |
| A4 | `route group at '/api/v1/knowledge' declares a … body limit above the profile ceiling` | the knowledge asset upload declared 25 MiB; a core member's own byte limit was refused outright (only install members were let through to the profile ceiling), and 25 MiB also exceeds the default ceiling | 16 MiB (`3c6619c24e`), and a core member's route limit is held to `server.max_route_body_bytes` like an install member's (the commit after it) |

Also observed:

- **A5. `future` did not compile for a consumer.** At `ee050a9cde` (on top of
  `46647c4cf4`, `db3916fb96`, `8df4da5ebf`) `systemprompt-device` fails:
  `client/hooks.rs:189` passes a `&NativeSessionId` where `&str` is wanted
  and `client/sessions.rs:56` passes `&str` to
  `ApiPaths::bridge_session_events(&ContextId)`. A typed-id change in
  `shared` landed without its callers. Re-check at the current head.
- **A6. The rule in A4 is asymmetric by accident.** `mount/admitted/mod.rs`
  trusted an install member with a byte limit and refused a core member the
  same thing. Core standing was strictly weaker than install standing there.
- **A7. Verification claims are local.** Phase commits record "N tests pass in
  throwaway workspaces", "not compiled in this checkout", "never run". Those
  are honest, and they are the gap: admission, provider resolution and mount
  checks only run in a real composition.

### A6. The phone's Schedules has a client and no server

`systemprompt-client` calls `GET` and `POST` `ApiPaths::SESSION_SCHEDULES`
(`/api/v1/sessions/schedules`, `crates/shared/client/src/runs/schedules.rs`)
and `systemprompt-mobile` draws a Schedules destination over it. No server
crate mounts that path: `crates/entry/agent-runs/src/http/sessions/mod.rs`
has `/`, `/{context_id}`, `/remote` and `/modes`, and its module comment
says schedules "are added as further parts". Only the scripted instance
(`crates/tests/scripted-instance`) answers it, so every mobile test passes.
Against a real instance the request falls into `/{context_id}` and returns
400 `ContextId: invalid character: found 's' at 0`; the phone shows
"This could not load" and New schedule lists no agent. Seen on a local
instance at `14bc92fd5d`, 2026-12-03.

### A7. A phone cannot register for push on a real instance

The phone sends its install id (a UUID) as `DEVICE_FINGERPRINT`
(`crates/app/mobile/src/app/platform.rs`, `device_fingerprint`). The devices
route (`crates/entry/notifications/src/http/devices`) requires the SHA-256
fingerprint a device certificate was enrolled under and answers 400
`invalid_device_fingerprint`. A phone signed in by pairing code has no
enrolled certificate, so there is no value it could send. The phone's Inbox
shows "Notifications could not be turned on" on every visit. The scripted
instance accepts any fingerprint.

Both are the same failure as A1 to A4 from the other side: a client contract
proven only against a test double. The composition test of D1 should drive
the real routes with `systemprompt-client`'s phone surface, and the scripted
instance should refuse what the server refuses.

## B. The template re-derives what core owns

Severity is the reviewer's; "drifted" means the copy already disagrees with
core.

### B1. Core types copied field for field

| Template | Core original | State |
|---|---|---|
| `ui-components/src/{table,form,data_list,chart}/mod.rs` (`TableColumn`, `FormField`, `FieldKind`, `FieldValue`, `DataItem`, `Chart*`) and a **second** copy in `ui-views/src/artifact/model.rs` | `crates/app/screens/src/store/artifact.rs` | three layers, two hand conversions, both held by `check-duplicate-types.allow` |
| `ui-views/src/slides/geometry.rs` (`SLIDE_WIDTH`, `SLIDE_HEIGHT`, `DeckFrame`) | `crates/domain/drive/src/collab/deck/mod.rs` | comment admits the copy |
| `ui-views/src/sheet/model.rs` (`SheetCellInput`, `SheetLine`, `SheetCellWrite`) | `collab/sheet.rs` (`LiveSheetCell`, `SheetAxis`, `LiveCellWrite`) | host files exist only to convert |
| `ui-views/src/editor/collab` (`CollabPushRefusal`, `CollabMode`) | `drive/src/client/collab_session.rs`, `collab_wire.rs` (`CollabRefusal`, `CollabJoinMode`) | re-typed |
| `hosts/desktop/src/platform` (`PdfSource`, `ThumbKey`, `DropFolder.id` as `String`) | `DocumentId`, `DocumentRevisionId`, `DocumentFolderId` | typed ids erased to strings, then re-parsed |
| `ui-views` `RowRef(String)` for call, message, part, document and notice ids | the typed ids in `systemprompt-identifiers` | one newtype for five id kinds |

### B2. Core business rules re-implemented

| Template | Core original | State |
|---|---|---|
| `ui-views/src/scheduled/form/schedule.rs` (`cron_fault`) and a second hand-written validator in `scheduled/strings/schedule.rs` | `crates/app/routines/src/clock/cron.rs` (`cron_problem`) | **drifted**: core disallows seconds and years, the view does not; the two template readers disagree with each other |
| `ui-views/src/scheduled/credentials/{rules,model}.rs` (`LONGEST`, `SHORTEST`, name rule, `SecretValue`) | `routines/src/credentials/rules.rs` | **drifted** in variant names |
| `ui-components/src/locale/relative.rs` (`Elapsed::from_seconds`), `ui-views/src/scheduled/model.rs` (`Until`) | `screens/src/governance` (`ago`) | third copy of the bucketing |
| `hosts/desktop/src/live/drive`: role name to access level and the ability table, three different format tables, `subject_kind == "user"` | `systemprompt-drive`, `systemprompt-models::documents` | compared as raw strings |
| `hosts/desktop/src/live`: knowledge error key to problem, rename as read-modify-save, lapse records, `rerun_of`, hand-parsed YAML front matter of plan files | `knowledge-entry` client, `harness client::instances`, `routines::{farm,plans}` | host-side domain logic |
| `ui-views/src/transcript/strings/say.rs` matches `"read" \| "edit" \| "write" \| "bash" …` | `PermissionRequest.permission` is a bare `String` in `screens/src/tools.rs` | core gives no enum, so every client re-lists |

### B3. Protocol machines living in a view crate

- **The live-edit session** (queue, flush, backoff, jitter, rejoin, sequence
  gaps, mode fallback, awareness throttle, presence timers):
  `ui-views/src/editor/collab/session`, about 600 lines with no Rune type in
  them. Core has only the routes. The phone can get it only by linking the
  desktop's view crate.
- **The transcript row model** (which parts are rows, when a reply is live,
  usage figures): `ui-views/src/transcript/rows`. `systemprompt-screens`
  already owns `summarize`, `output`, `todos`.
- **Two Markdown writers and a reader**:
  `ui-views/src/knowledge/document/markdown` and
  `ui-views/src/editor/markdown.rs`. They disagree with each other, and the
  knowledge one **corrupts documents on save**: `*italic*` is written back
  as `\*italic\*`, table alignment rows are dropped, ordered lists restart
  at 1. Core owns the document model and its Markdown round trip.
- **The phone's bind layer**: `ui-phone/src/bind` dedupes messages against
  core's sent entries, decides a run ended by scanning the event log, walks
  untyped JSON for `delta`/`toolCallName`/`message`, builds a `DeviceId`
  as `"desk-" + fingerprint`, and hand-rolls a codec for core's `Settings`.

### B4. Parsing core's strings to recover data

`ui-views/src/transcript/error_strings.rs` searches the message for
`"authz denied ["`, `"authz_hook_fault"`, `"[GOVERNANCE]"` and
`"secret detected:"`, decides retryability from the match, and re-parses the
secret-scan sentence down to "a"/"an". A rewording in the gateway turns
"governance unreachable, retry" into "a rule refused this". Core knew the
cause as data and formatted it away.

### B5. Exemptions that record a breach

`check-duplicate-types.allow` (ui-components, ui-views),
`lint-json-value.allow` (ui-phone, hosts/desktop), `lint-core-globals.allow`
(five crates) and `check-dead-pub.allow` each hold entries whose cause is a
copy of core or a missing core type. `lint-raw-ids` passes on the erased ids
in B1 only because the fields are named `document`, `revision`, `id`.

## C. Why it happened

1. **Port by transcription.** The DynWork phases were written "as written"
   from another codebase: core half and template half in parallel sessions,
   each inventing the shapes it needed when the other side had not landed.
2. **Core API gaps filled downstream.** Where core had no enum
   (`PermissionKind`, session mode, `GovernanceCause`, document format,
   run end) the template matched strings instead of the gap going back to
   core. `docs/ui/UPSTREAM-REQUESTS.md` in the template is 20 lines.
3. **No joint gate.** Core's tests run in core; the template's in the
   template; nothing boots the pair. A1 to A4 each survive every existing
   check.
4. **Gates read names, not meaning.** Duplicate-type and raw-id gates were
   satisfied by allowlists and by field naming.

## D. What closes it

In order:

1. **Core proves itself in a composition.** A test in core that admits the
   reference composition with every optional feature and resolves providers
   in the three contexts (server, CLI, MCP host), then mounts the routes.
   That one test catches A1 to A4. Compile every crate a consumer links
   before pushing a typed-id change (A5).
2. **Give the template the data it is guessing.** In
   `systemprompt-screens`: `GovernanceCause`, `PermissionKind`, a typed
   session mode, the transcript row model, `Weeks` on `Ago`. In
   `systemprompt-mobile`: a deduplicated transcript and a typed end on
   `ConversationSnapshot`, text on `SessionEvent`, `desktop_id()`, serde on
   `Settings`, a wire name on `Feature`. In `systemprompt-drive`: typed
   document format, access and shape kinds.
3. **Move the protocol machines into core**, behind the features that already
   exist: the collab session into `systemprompt-drive` (`collab`), one
   Markdown reader and writer beside the documents model, cron and credential
   rules re-exported from `systemprompt-routines` in a slice a phone build
   can link.
4. **Delete the copies in the template** (B1, B2) and the allowlist entries
   with them; lower the ceilings.
5. **Gate the boundary.** A template gate that fails on a public type in
   `extensions/ui` whose name and field set match a core type, and
   `lint-raw-ids` by type rather than by field name. A pin move runs the
   boot proof before it is committed.

Until 1 lands, a core rev is not pinnable on the strength of its own tests.
