# F2. Components and gallery

**Goal.** Our components on rune-kit, each with a gallery story per state, scheme and brand, proven headlessly.

**Entry.** F1b closed.

**Specification.** `../architecture/02-rune-integration.md` section 4; `../architecture/03-motion.md`; `../testing/02-headless.md`.

## Wave A: models and components, two lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F2-A1 Screen models in core** | core | `crates/app/harness/src/client/**` | Every model a screen reads becomes a plain struct beside the client state machines. No toolkit type |
| **F2-A2 Component port** | template | `extensions/ui/crates/ui-components/src/{badge,button,dialog,empty_state,feedback,icon_button,indicators,layout,list_row,menu,select,text_field,toggle}/**` | Port the 13 components in `extensions/harness/shared/src/components` onto rune-kit; sizes, radii and motion from tokens only |

**Wave gate (L1).** Offline check of core and `extensions/ui`.

## Wave B: rich views, gallery, gates, three lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F2-B1 Markdown, diff, code** | template | `extensions/ui/crates/ui-components/src/{markdown,diff,code}/**` | On rune-kit, using its diff view in place of `extensions/harness/shared/src/diff/` |
| **F2-B2 Gallery** | template | `extensions/ui/crates/ui-gallery/**`; `ui.just` recipes `ui-snap` and `ui-tour` (through the integrator) | One story per component per state; variants by scheme and brand; tree assertions per story |
| **F2-B3 Static gates** | template | `scripts/check-raw-metrics.sh`, `scripts/check-motion-tokens.sh` and their exemption lists | G4, G5 (static), each with a self-test |

**Wave gate (L1).** G4, G5; G7 over the stories the wave added.

## Stage gate (L2)

- G4, G5, G7 for the gallery.
- Headless states: every gallery story, light and dark, `systemprompt` and `graphite`, regular size class.

## Exit criteria

1. Stage gate green at one commit.
2. Every model a screen reads is a plain struct in core `crates/app/harness`. No screen is ported while its model lives in a view file.
3. A person has signed the gallery's screenshots; dated line here.

## Debt removed

Raw pixel sizes in the component files (`list_row`, `empty_state`, `select`, `dialog`, `badge`, `feedback`, `menu`, `indicators`, `layout`); `shared/src/motion.rs` millisecond constants; the hand-built diff model.

## Decisions reserved to people

- Visual quality of the gallery.

## Screen models moved to core (lane F2-A4)

The models live in core `crates/app/harness/src/client/screen/`, behind the
`client` feature, plus `composition` (which links the engine, whose store
types the models are built from) for the engine-built ones; a phone links no
engine.
Paths in the File column are under the template's `extensions/harness/`.
"Moved" means core holds the type and its tests. "Switched" means the
template's views read core's type and the template's copy is deleted (lane
F2-A4T, template `33539d93` to `118829e0`, merged locally as `0e24fd7b`; the
shell is pinned to core `6e2d2652f7`).

| Template type | File | What it models | Core module | Status |
|---|---|---|---|---|
| `Route` | `views/src/state/app_state.rs` | where the main area is | `client::screen::frame::Route<K>` | Switched; `AppState.route` holds `frame::Route<ScreenKey>` and the template's enum is gone Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| (inline in `Frame::render_main`, `sync`) | `views/src/frame/mod.rs` | home or session pane, settings, extension screen; whether the sign-in gate covers the window | `client::screen::frame::{FrameModel, MainArea}` | Switched: the frame's main-area and gate decision reads `FrameModel`. `Frame`, `SessionPane`, `Screens` hold toolkit entities: refused Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| (inline in `TitleBarView::render`) | `views/src/titlebar.rs` | sidebar toggle state, open project, project count, signed-in | `client::screen::frame::{TitleBarModel, ProjectEntry}` | Switched. `TitleBarModel.signed_in` is built but not read yet (the extension entries and governance pill still show when signed out). The app name and channel are brand data and stay in the template; `TitleBarView` is drawing Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `DayBucket`, `bucket` | `views/src/state/session_list.rs` | the day group of a session | `client::screen::sidebar` | Switched; `views/src/state/session_list.rs` is deleted Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `EmptyList`, `empty_list` | `views/src/state/session_list.rs` | loading, no sessions, no matches | `client::screen::sidebar` | Switched Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `SessionRow`, `SessionList` | `views/src/state/session_list.rs` | roots newest first, children under parents, search and expansion | `client::screen::sidebar` | Switched; `AppState.sessions` holds core's `SessionList` Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| (inline in `SidebarView::render_row`, `render_list`) | `views/src/sidebar.rs` | a row's title, selection and busy flag; rows or the empty state | `client::screen::sidebar::{SessionEntry, SidebarRow, SidebarModel, SidebarInput}` | Switched. The expanded set and `local_day` stay view state and are passed in; `SidebarView` is drawing Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `SessionModel::{title, diff, is_reverted, is_busy}` | `views/src/state/session_model.rs` | the session header: title, run, change summary, revert, subagent, failure | `client::screen::session_header::{HeaderState, SessionHeader, RunPhase}` | Switched: `SessionModel::header()` returns core's `HeaderState`, busy checks read `RunPhase`, and `SessionModel::{is_busy, title, diff, is_reverted}` are gone. Titles are now trimmed. The reducer `SessionModel` itself is state: not moved Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `DiffLine`, `Hunk`, `FilePatch`, `FileStatus`, `LineKind`, `Patch`, `Stat`, `Segment`, `fold_unchanged`, the parser | `shared/src/diff/{model,parse}.rs` | a parsed unified diff and its folding | `client::screen::diff` | Switched: the diff view draws core's `Patch`; `shared/src/diff/{model,parse}.rs` are deleted. `DiffView`, `DiffStat`, `rows.rs` are drawing: refused; `ExpandedFolds` is view-local state: refused Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `ModelEffect`, `upsert_message`, `remove_message`, `upsert_part`, `remove_part`, `append_delta`, `message_mut`, `remove_by` | `views/src/state/transcript.rs` | the transcript reducer's order-keeping edits and their effect | `client::screen::transcript` | Moved; the functions are now `pub` (were `pub(crate)`) Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `ToolKind`, `Outcome`, `Phase`, `ToolSummary`, `TodoLine`, `summarize`, `truncate`, `metadata`, `metadata_text`, `output`, `exit_code`, `child_session`, `todos` | `views/src/transcript/tool_info.rs` | tool rows | `client::screen::transcript` | Moved; `ToolSummary.{name, title}` are `pub`. `ToolKind::icon` maps to the shell's `IconName`: drawing, refused, stays in the template as a view-side match on `ToolKind` Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `Submission`, `CommandCall`, `Intent`, `classify`, `slash_command` | `views/src/state/input.rs` | the composer's submission | `client::screen::composer` | Moved; `CommandCall` fields are `pub`. `Selection` (the picked agent and model) is view-local state: refused Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `SubmitRoute`, `submit_route` | `views/src/state/rules.rs` | where a submission goes | `client::screen::composer` | Moved. The rest of `rules.rs` (`load_applies`, `session_to_restore`, `restore_shows_session`, `LinkedSessionProject`, `owns`, `settle_diffs`) decides app-state navigation, not a screen: not moved Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `Ago`, `ago`, `SyncLine`, `KeyTrust`, `InstanceAction`, `Fix`, `fix`, `LastSynced`, `remember_synced` | `views/src/governance/model.rs` | the governance page's sync lines and fixes | `client::screen::governance` | Moved; `LastSynced` fields are `pub`. `SyncLine::tone` returns the shell's `Tone` (a colour role): refused, stays a view-side match |
| `InstanceModel`, `Inputs`, `instances`, `display_name`, `host`, `short_fingerprint` | `views/src/governance/model.rs` | one instance's row | `client::screen::governance` | Moved; fields are `pub`. `display_name` returned a sentence built by `strings::governance::name_with_host`; it now returns the typed `InstanceName::{Label, Host, LabelAndHost}` and `InstanceModel.name` holds it, so the shell words it |
| `DriveLoad`, `BrowseScope`, `SortKey`, `sort_documents`, `Browse`, `FolderRow`, `folder_rows`, `AnchorChoice`, `PreviewText`, `PREVIEW_LIMIT`, `EXCERPT_CHARS`, `web_link`, `local_path`, `DriveTarget`, `SyncFolder`, `default_folder` | `views/src/drive/model/*.rs` | drive pages | `client::screen::drive` (behind `composition`: it reads `systemprompt_drive`'s rows) | Moved. `SyncFolder::resolve` now takes `Result<Option<PathBuf>, &E>` (the chosen folder, or the settings error) instead of `Result<DriveSettings, &SettingsError>`: the client layer may not name `members` or `extension` (`lint-module-order`); the caller passes `settings.map(|s| s.folder)` Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `FolderNode`, `CommentThread`, `DriveFailure` (with `From<&DriveError>`), `folder_tree`, `comment_threads` | `views/src/drive/items.rs` | the folder tree, comment threads, failure kinds | `client::screen::drive` | Moved. The re-exports of `DocumentItem`, `document_items` and the protocol types (`ShareState`, `ShareGrant`, `ProposalItem`, `RevisionItem`) are not models: the shell imports them from `systemprompt_drive::view` and `systemprompt_models::documents::client` Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `FactAction`, `ActionOutcome`, `Decision`, `DecisionOutcome`, `FactDetail`, `FactFilter`, `FilterError`, `PAGE_SIZE`, `FactListing`, `Load`, `ProposalInbox`, `LatestReplies`, `Availability`, `BrainFailure` | `views/src/brain/model/*.rs` | brain screen | `client::screen::brain` | Moved, with three constructors left behind because they name `members` (`lint-module-order`): `Availability::of(&EnabledExtensions, BrainStatus)`, `BrainFailure::of(&BrainError)` and `FactFilter::query -> FactQuery`. Each belongs in `members::brain` as a `From` impl (members may name client); until a core lane adds them the template keeps those three functions. `BrainFailure::of_client` is `pub`. `Load::settle` takes `Result<T, BrainFailure>` and no longer logs: the call site logs the error Superseded 2026-12-05: the brain models are in `systemprompt-screens`, and the template crate `systemprompt-device-members` converts its own types to them. |
| `RulesError`, `Entry`, `FileRules`, `EditValue`, `RuleEdit`, `ShownRule`, `Group`, `parse_file`, `add_edit`, `remove_edit`, `to_json`, `group` | `views/src/settings/permissions/rules.rs` | permission settings | `client::screen::settings` (behind `composition`) | Moved. `parse_file` reads JSON with comments through `jsonc-parser`, so the template's `jsonc.rs` (`strip_jsonc`) is not moved and goes with the switch; `RulesError::Parse` carries `jsonc_parser::errors::ParseError`. `Source` (which file a rule came from) is built by `load.rs`, which reads files: not moved Superseded 2026-12-05: this model and its builder now live in the template crate `systemprompt-ui-screens`; core holds no such module. |
| `SessionState`, `SessionStateEvent` | `views/src/state/session_state.rs` | the open session as a toolkit entity | none | Refused: a toolkit entity |

The second half (lane F2-A5, core, wave 6) moved the transcript reducer and
tool rows, the composer, governance, Drive, Brain and permission settings
into `client::screen`, each with its tests in
`crates/tests/unit/app/harness/src/client/screen/`. Brain, composer,
governance and transcript need only `client`; the composer, Drive and settings
need `composition` (they read `systemprompt_drive` and
`jsonc-parser`), and `Cargo.toml` is unchanged. Nothing in
`client::screen` names `members` or `extension`. Lane F2-A5T follows in
the template: the views switch to the core types and delete their copies, as
F2-A4T did for the first half.

Refused in the second half, with the reason:

- `ToolKind::icon`, `SyncLine::tone`: they return the shell's icon and
  colour role. That is drawing, so they stay as view-side matches on the
  core enums.
- `strings::governance::name_with_host` inside `display_name`: a sentence.
  Core returns `InstanceName` and the shell words it.
- `Selection` (composer agent and model picks): view-local state.
- `rules.rs` navigation decisions other than `SubmitRoute`: app state,
  not a screen.
- `Source` and `load.rs` (permissions): file I/O.
- `jsonc.rs`: replaced by `jsonc-parser`, which core already uses.
- The protocol re-exports in `drive/items.rs`: not models.
- `Availability::of`, `BrainFailure::of`, `FactFilter::query`: they name
  `members`, which the client layer may not name. Each becomes a `From` in
  `members::brain` in a later core lane. Until then the template keeps them. Superseded 2026-12-05: those conversions live in the template crate `systemprompt-device-members`.

## Gallery findings (wave 6, lane F2-FIX)

Found by the gallery lane (F2-B1) in the contact sheet and the tree tour;
reported, not fixed. Lane F2-FIX in wave 6 fixes them in `ui-components` and
updates the stories' expectations.

| Component | What is wrong | Story that shows it |
|---|---|---|
| Select | The option list opens offset to the right of the trigger, not aligned with it | `select/open` |
| Tooltip | Drawn centred in the viewport, away from its trigger | `tooltip/shown` |
| Dialog | The body child has no padding and sits on the dialog's left edge | `dialog/*` |
| Markdown | The h1 is drawn smaller than the h2; the diff fence falls below the 720x480 viewport | `markdown/document` |
| Diff view | No Tab stops, so "Collapse file" and the fold controls cannot be reached by keyboard; the diff group has no label | the diff stories |
| Divider | Absent from the accessibility tree; the tour falls back to Rune's element list | the divider stories |
| Menu | The separator has no key, so the story pins only the items either side | `menu/separator` |
| Several | Keys repeated inside components (`input`, `close`, `scroll`, `option0`, `segment0`, `new` in a split diff) collide when two such components share a page; repeated keys are left out of expectations | the stories of those components |
| Toast | The Undo button has no key, so it appears in the focus order as its group, `actions` | the toast stories |
| Badge | Every badge has the `status` role, so screen readers may announce badges as live updates | the badge stories |
