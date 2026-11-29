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
"Moved" means core holds the type and its tests; the template views switch to
it and delete their copy in a later lane, after the core pin moves.

| Template type | File | What it models | Core module | Status |
|---|---|---|---|---|
| `Route` | `views/src/state/app_state.rs` | where the main area is | `client::screen::frame::Route<K>` | Moved; the extension screen key is the parameter `K` (the template's `ScreenKey`) |
| (inline in `Frame::render_main`, `sync`) | `views/src/frame/mod.rs` | home or session pane, settings, extension screen; whether the sign-in gate covers the window | `client::screen::frame::{FrameModel, MainArea}` | Moved. `Frame`, `SessionPane`, `Screens` hold toolkit entities: refused |
| (inline in `TitleBarView::render`) | `views/src/titlebar.rs` | sidebar toggle state, open project, project count, signed-in | `client::screen::frame::{TitleBarModel, ProjectEntry}` | Moved. The app name and channel are brand data and stay in the template; `TitleBarView` is drawing |
| `DayBucket`, `bucket` | `views/src/state/session_list.rs` | the day group of a session | `client::screen::sidebar` | Moved |
| `EmptyList`, `empty_list` | `views/src/state/session_list.rs` | loading, no sessions, no matches | `client::screen::sidebar` | Moved |
| `SessionRow`, `SessionList` | `views/src/state/session_list.rs` | roots newest first, children under parents, search and expansion | `client::screen::sidebar` | Moved |
| (inline in `SidebarView::render_row`, `render_list`) | `views/src/sidebar.rs` | a row's title, selection and busy flag; rows or the empty state | `client::screen::sidebar::{SessionEntry, SidebarRow, SidebarModel, SidebarInput}` | Moved. The expanded set stays view state (it is passed in); `SidebarView` is drawing |
| `SessionModel::{title, diff, is_reverted, is_busy}` | `views/src/state/session_model.rs` | the session header: title, run, change summary, revert, subagent, failure | `client::screen::session_header::{HeaderState, SessionHeader, RunPhase}` | Moved as a read model. The reducer `SessionModel` itself is state, owned by the state lane: not moved |
| `DiffLine`, `Hunk`, `FilePatch`, `FileStatus`, `LineKind`, `Patch`, `Stat`, `Segment`, `fold_unchanged`, the parser | `shared/src/diff/{model,parse}.rs` | a parsed unified diff and its folding | `client::screen::diff` | Moved. `DiffView`, `DiffStat`, `rows.rs` are drawing: refused; `ExpandedFolds` is view-local state: refused |
| `ModelEffect`, transcript upserts | `views/src/state/transcript.rs` | the transcript reducer | `client::screen::transcript` | Not reached |
| `ToolKind`, `Outcome`, `Phase`, `ToolSummary`, `TodoLine` | `views/src/transcript/tool_info.rs` | tool rows | `client::screen::transcript` | Not reached |
| `Submission`, `CommandCall`, `Intent`; `SubmitRoute` | `views/src/state/{input,rules}.rs` | composer state | `client::screen::composer` | Not reached; the state lane plans changes here |
| `Ago`, `SyncLine`, `KeyTrust`, `InstanceAction`, `Fix`, `LastSynced`, `InstanceModel`, `Inputs` | `views/src/governance/model.rs` | governance page | `client::screen::governance` | Not reached |
| `DriveLoad`, `BrowseScope`, `SortKey`, `Browse`, `FolderRow`, `PreviewText`, `SyncFolder`, `DriveTarget` | `views/src/drive/model/*.rs` | drive pages | `client::screen::drive` | Not reached |
| the `brain/model/*` types | `views/src/brain/model/` | brain screen | `client::screen::brain` | Not reached |
| `Entry`, `FileRules`, `RuleEdit`, `ShownRule`, `Group` | `views/src/settings/permissions/rules.rs` | permission settings | `client::screen::settings` | Not reached |
| `SessionState`, `SessionStateEvent` | `views/src/state/session_state.rs` | the open session as a toolkit entity | none | Refused: a toolkit entity |
