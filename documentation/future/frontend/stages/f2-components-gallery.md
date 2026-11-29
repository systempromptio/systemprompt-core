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
`client-screens` feature (`client` plus the engine, whose store types the
models are built from; not part of `client-all`, so a phone links no engine).
Paths in the File column are under the template's `extensions/harness/`.
"Moved" means core holds the type and its tests. "Switched" means the
template's views read core's type and the template's copy is deleted (lane
F2-A4T, template `33539d93` to `118829e0`, merged locally as `0e24fd7b`; the
shell is pinned to core `6e2d2652f7`).

| Template type | File | What it models | Core module | Status |
|---|---|---|---|---|
| `Route` | `views/src/state/app_state.rs` | where the main area is | `client::screen::frame::Route<K>` | Switched; `AppState.route` holds `frame::Route<ScreenKey>` and the template's enum is gone |
| (inline in `Frame::render_main`, `sync`) | `views/src/frame/mod.rs` | home or session pane, settings, extension screen; whether the sign-in gate covers the window | `client::screen::frame::{FrameModel, MainArea}` | Switched: the frame's main-area and gate decision reads `FrameModel`. `Frame`, `SessionPane`, `Screens` hold toolkit entities: refused |
| (inline in `TitleBarView::render`) | `views/src/titlebar.rs` | sidebar toggle state, open project, project count, signed-in | `client::screen::frame::{TitleBarModel, ProjectEntry}` | Switched. `TitleBarModel.signed_in` is built but not read yet (the extension entries and governance pill still show when signed out). The app name and channel are brand data and stay in the template; `TitleBarView` is drawing |
| `DayBucket`, `bucket` | `views/src/state/session_list.rs` | the day group of a session | `client::screen::sidebar` | Switched; `views/src/state/session_list.rs` is deleted |
| `EmptyList`, `empty_list` | `views/src/state/session_list.rs` | loading, no sessions, no matches | `client::screen::sidebar` | Switched |
| `SessionRow`, `SessionList` | `views/src/state/session_list.rs` | roots newest first, children under parents, search and expansion | `client::screen::sidebar` | Switched; `AppState.sessions` holds core's `SessionList` |
| (inline in `SidebarView::render_row`, `render_list`) | `views/src/sidebar.rs` | a row's title, selection and busy flag; rows or the empty state | `client::screen::sidebar::{SessionEntry, SidebarRow, SidebarModel, SidebarInput}` | Switched. The expanded set and `local_day` stay view state and are passed in; `SidebarView` is drawing |
| `SessionModel::{title, diff, is_reverted, is_busy}` | `views/src/state/session_model.rs` | the session header: title, run, change summary, revert, subagent, failure | `client::screen::session_header::{HeaderState, SessionHeader, RunPhase}` | Switched: `SessionModel::header()` returns core's `HeaderState`, busy checks read `RunPhase`, and `SessionModel::{is_busy, title, diff, is_reverted}` are gone. Titles are now trimmed. The reducer `SessionModel` itself is state: not moved |
| `DiffLine`, `Hunk`, `FilePatch`, `FileStatus`, `LineKind`, `Patch`, `Stat`, `Segment`, `fold_unchanged`, the parser | `shared/src/diff/{model,parse}.rs` | a parsed unified diff and its folding | `client::screen::diff` | Switched: the diff view draws core's `Patch`; `shared/src/diff/{model,parse}.rs` are deleted. `DiffView`, `DiffStat`, `rows.rs` are drawing: refused; `ExpandedFolds` is view-local state: refused |
| `ModelEffect`, transcript upserts | `views/src/state/transcript.rs` | the transcript reducer | `client::screen::transcript` | Not reached; lane F2-A5 |
| `ToolKind`, `Outcome`, `Phase`, `ToolSummary`, `TodoLine` | `views/src/transcript/tool_info.rs` | tool rows | `client::screen::transcript` | Not reached; lane F2-A5 |
| `Submission`, `CommandCall`, `Intent`; `SubmitRoute` | `views/src/state/{input,rules}.rs` | composer state | `client::screen::composer` | Not reached; lane F2-A5 |
| `Ago`, `SyncLine`, `KeyTrust`, `InstanceAction`, `Fix`, `LastSynced`, `InstanceModel`, `Inputs` | `views/src/governance/model.rs` | governance page | `client::screen::governance` | Not reached; lane F2-A5 |
| `DriveLoad`, `BrowseScope`, `SortKey`, `Browse`, `FolderRow`, `PreviewText`, `SyncFolder`, `DriveTarget` | `views/src/drive/model/*.rs` | drive pages | `client::screen::drive` | Not reached; lane F2-A5 |
| the `brain/model/*` types | `views/src/brain/model/` | brain screen | `client::screen::brain` | Not reached; lane F2-A5 |
| `Entry`, `FileRules`, `RuleEdit`, `ShownRule`, `Group` | `views/src/settings/permissions/rules.rs` | permission settings | `client::screen::settings` | Not reached; lane F2-A5 |
| `SessionState`, `SessionStateEvent` | `views/src/state/session_state.rs` | the open session as a toolkit entity | none | Refused: a toolkit entity |

The second half of the inventory is lane F2-A5 (core, wave 6): the transcript
reducer and tool rows, the composer, governance, Drive, Brain and permission
settings, each moved into `client::screen` with its tests. Lane F2-A5T follows
it in the template: the views switch to the core types and delete their
copies, as F2-A4T did for the first half.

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
