# F3. Desktop screens

**Goal.** Every desktop tour state is drawn by Rune, meets the UX bar U1 to U12 ([`../architecture/04-ux-bar.md`](../architecture/04-ux-bar.md)) and is proven headlessly; then gpui is deleted.

**Entry.** F2 closed (locally on 2026-11-29; hosted proof running).

**Specification.** `../architecture/02-rune-integration.md`; `../architecture/03-motion.md` section 2; `../testing/02-headless.md`; the tour list `extensions/harness/tests/tour/states.txt` (58 rows, 30 manual today).

Programme waves 7 to 12. At most four lanes open and two compiling, `CARGO_BUILD_JOBS=3`, one target directory per lane deleted at hand-off; the wave gate runs on the merged tree before the push. The terminal and preview (rows 23, 24) and parallel sessions (22) land with harness S5 wave D, on these components.

## Stage F3-N: native feel, first (opened 2026-11-30)

**Everything below this section is paused until this gate is signed.** Specification: [`../architecture/05-native-feel.md`](../architecture/05-native-feel.md). No more than three lanes; none adds a screen.

| Lane | Repo | Work |
|---|---|---|
| **N-A One real window** | template, core | The Rune desktop host runs frame, conversation, composer and model picker against a live instance (sign-in, sessions, send, stream, approve). Needs core lane F3-C3 only where the views still import the engine. Closes NF-20 |
| **N-B Quiet kit** | template | `ui-components` and `ui-views`: Fluent motion only where `../architecture/05-native-feel.md` section 4 lists it (F-D26: the one connected flight of a session's title from its Home row to its tab and header, Home's first-show stagger of at most 8 rows 20 ms apart, the four signature moments; no rolls, no press scale, no page slides) (N1); hover and press as colour only (N2); icon buttons with tooltips carrying name and shortcut, key hints out of controls (N3); one surface language and radius, notch on the brand mark only (N5); muted one-line empty states (N4); popups anchored and contained (N8); compact rows (N9). Closes NF-09, NF-12 to NF-15, NF-17, NF-21 |
| **N-C Native host** | template | App icon on the window, taskbar and tray on Windows, macOS and Linux; a tray or menu-bar item; pointer shapes with a bundled fallback; embedded fonts verified as the drawn family; Wayland and software-rendering paths; native window controls; Windows and macOS installers of the Rune host. Closes NF-03 to NF-06, NF-18, NF-19 |
| **N-D Proof rewritten** | template | Tree rules for N1, N3, N6, N8; the motion audit fails on motion outside the allowed table; tour expectations re-recorded once N-B lands; the 233 known failures re-triaged against the new bar. Closes NF-22 |
| **N-E First run** | template, core | The default instance and the sign-in gate (NF-11); an instance that admits no extension says so in place (NF-10); the local flavours enable bridge discovery |

The GPUI shell got no work and was deleted inside this stage on 2026-11-30 (template `798bec04`; N13, F-D24; was wave 12), once the Rune window covered sign-in, sessions, send, stream, approve and the picker. That closed NF-01, NF-02, NF-07 and NF-08. There is one `harness` binary, the Rune host, and one installer.

State, 2026-11-30: N-B is split into the theming session's lanes T1 to T4. T1 (kit motion: overlays fade only, one panel curve, hover and press in one frame) landed at template `50dd2c64`.

Theming session, 2026-11-30 14:30 (lanes N-B and N-D). All on `future` at template `55b2aed7`: `ui-check` clean, `ui-test` 775 pass and 0 fail, the tour green over 1512 cells (ledger 80), `ui-views` type-checks for Android. The table below is the morning's lanes; the afternoon's work answers the owner's Windows review (NF-23 to NF-34, NF-39, decision 18; register in `../architecture/05-native-feel.md` section 5.1, what the hosts must pass in the master plan section 11). No NF row is closed by theming: each waits for a capture read by the owner.

| Lane | On `future` | What it is |
|---|---|---|
| T1 kit motion | template `50dd2c64`, `d7ebd1a0` | Overlays fade only, one panel curve, hover and press in one frame, static skeletons, overlay exit, drawer fixes |
| T2 chrome, surfaces, theme | template `abe746aa`, `c871056d` | One surface language and radius; the notch on the brand mark only (`NOTCHED_SURFACES` in `ui-theme/src/fixed.rs`, F-D25); native motion tokens in `ui-theme`; the web console's tokens byte-identical |
| T3 frame, conversation, composer, pickers, docks | template `6940b97d`, `66f83bb3`, `2fa8c551`, `954d857e` | Icon destinations with tooltips, key hints out of controls, disabled destinations with their reason (N11), controls a host can leave out (N13), the failed session list |
| T4 sign-in, settings, governance, notifications, Drive, Brain | template `0289d584`, `3562f41c`, `2e21ea46` | One-line empty states, compact rows, three sign-in refusals |
| T5 proof (N-D) | template `b0e8d98c`, `3fbba54d` | Tree rules N1, N3, N6, N8; the motion audit fails on motion outside section 4; `KNOWN.tsv` 233 to 187; stale gate exemptions cleared. Expectations are re-recorded at milestone 2 |
| T6 views off the engine | template `7addfc33`, `f1a4a122` | Nothing in `ui-views` outside `src/phone` names the engine, the harness or the device (blocker B1, template half) |
| T7 specification | core `2e17b5c27f` | `03-motion.md`, `04-ux-bar.md`, the experience standard and the waves table follow the native bar |
| Still by default (superseded on 2026-11-30 by the F-D26 row below) | template `44b18cb4` | `motion::still_root` at the frame root: Rune's 0.3 s fade on late mounts is off unless the kit's overlay, panel or disclosure helpers opt back in |
| Fluent motion and materials (F-D26) | template `8f9aae69` | `motion::{flyout, dialog, entrance, staggered, connected}` on the WinUI tokens; `surface::material` (Mica Alt ground, Acrylic transient surfaces) gated by `environment`; signature moments in `effects` painted by the host's rune-fx compositor (`platform/fx.rs`). Supersedes still by default |
| P1 reading column, header, message, composer edge (theming, 2026-12-01) | template `11ddb887`; type-checks at `849639e7` (milestone 1), no capture | One centred column from `TimelineWidth` (680, 800, 1040 pt) and the `LayoutPrefs` type; `FrameParts.head` draws the session title on the ground with a hairline; the run dot only where the signature moments are off; one message fill; a hairline composer edge. NF-40, NF-43 (host half owed: section 11 of the master plan), NF-44, NF-48 |
| P2 effects and materials (theming) | template `ce6fffe2`; type-checks at `849639e7`, no capture | The wash as three radial lights with a strength per scheme; shimmer, glow and blur values as theme tokens (`Tokens.effects`, `Materials.overlay_blur`); the glow held at zero after `emphasis`; dialog tint 0.92 and 0.90; `install_with` and the system accent. NF-41, NF-42 (the glyph mask is the compositor's), NF-46 |
| P3 model picker (theming) | template `d1366be8`, list fix `1a9f4433`; type-checks, its 30 tests pass, no capture | Groups by provider, Recent first and Other last; 40 pt rows with tags from real fields; the detail as a card beside the active row; an overlay scroll bar and an edge fade; a close control with no fill. NF-45 |
| L1 side tabs (theming) | template `f295c550`; type-checks, no capture | The open sessions as a strip at the leading edge on the window's material, folding to an icon rail, from the model the top strip takes (`frame/side_tabs.rs`, `side_caption.rs`). Host owed: request 5 |
| L2 Appearance preferences (theming) | template `0728519a`, `dea4b3a1`; type-checks, no capture | Colour theme, interface layout, timeline width, conversation, text and motion as groups; one `SetPref(Pref)`; `settings_with` draws the page with a host's `Prefs` at every size. Host owed: request 6 |
| L3 colour themes at run time, F6a (theming) | template `5ecaf182`; type-checks, no capture | 31 themes from seed palettes through the importer, each passing core's contrast table in both schemes, laid over the installed brand by `ui-theme`. Host owed: request 7 |
| L5 pointer shapes (theming) | template `53979d6e`; type-checks, its tests pass | The arrow over anything pressable, the I-beam over text, the hand over links, the resize shape on a splitter, named once in the kit |
| L6 preferences take effect (theming) | template `07422048`, `849639e7`, fold test `1a9f4433`; type-checks, its tests pass | Long messages fold under Show more, tool code blocks wrap or scroll, a reply names its agent; families and a size step reach the tokens; the still wash is keyed apart from the moment. Gaps: `../architecture/06-layout-and-appearance.md` section 5 |
| T5a proof to the Fluent bar (theming) | template `ceb7760e`; type-checks. Expectations not re-recorded | A duration must be a motion token; the four signature moments absent with effects off and under reduced motion; one running indicator; the audit's table from sections 4.1 and 4.2; 19 gallery stories. The states for today's app are the host's source (request 8) |
| A Windows accent (theming) | `systempromptio/rune` `fix/windows-accent` `e7a2e3c9`; not in the patch table, not run on Windows | `Cx::accent` from the registry's accent palette, following changes. Host owed: requests 4 and 9 |

State of these lanes, 2026-12-01 08:30: all on `future` at template `1a9f4433`. Milestone 1 ran `ui-check` (clean) and `ui-test` (1000 pass, 38 fail at first; theming's fixed, the accent test not re-run; master plan section 5). The state sheet, the re-record and a Windows walk have not run, so no row above has a capture and none of NF-40 to NF-48 is closed.

Harness session, 2026-11-30 10:55 (lanes N-A, N-C, N-E, the deletion, core F3-C3). All written and on `future` at core `a04a9c9ae3`, template `759ef4c4`. The host compiles clean on Linux and for Windows (library, binary, tests, no warning) and the window has opened once on WSL; **no step of the walk has been done by a person or a machine**, so no NF row of the host is closed.

| Lane | On `future` | What it is |
|---|---|---|
| F3-C3 (H1) | core `82addc82c9`, `e03e8fb98c` | Plain engine and client types in `systemprompt-screens`, re-exported at their old paths, and the tool-row functions theming asked for. Compiles (root build); pinned by every template workspace |
| N-A (H2) | template `8e6a8384`, `c1872e03` and the live follow-up | `hosts/desktop/src/live`: the default run mode is the live app (sign-in gate, session list, new session, send, streamed reply, approvals, model picker, relaunch restore) on the harness client; the tour keeps `--state`, `--scene`, `--tour`. Compiles; opened on WSL for 25 s; unproven against an instance (walk table below) |
| N-C (H3) | template `4fc15bff`, `bc6dd825` | `hosts/desktop/src/platform`: icon, tray or menu-bar item, Wayland with an X11 fallback, CPU renderer when there is no GPU, the drawn-font check, logging, single instance; installers and the Harness workflow build the Rune host as `harness`; headless `login` and `run`; the deep-link parser. Compiles on Linux and Windows; the hosted Harness workflow is green on `759ef4c4` (Windows installer and test install, Linux, macOS app bundle); a Windows Dev installer is built on the owner's machine and not yet run. Seen on WSL: X11 fallback, CPU renderer, embedded family, desktop entry and icon. Not seen: the tray (no session bus in that shell), any pointer shape |
| N-E (H4) | core `7ed0691147`, `79490d37d9`; template `047224af` | Dev opens on `http://127.0.0.1:8080`, release channels ask; discovery says whether the instance serves the harness and which extensions it admits; the manifest refuses a harness by name; sign-in names both refusals; `systemprompt admin bridge enable-harness --user-id <user>`; the local flavours configure discovery and admit Drive, Brain and Governance. Compiles, core and template; no sign-in has been tried |
| Deletion (H8) | template `798bec04`, `1e4b19a5` | The four GPUI crates, six test crates, `gpui-kit` and its licence exceptions are gone (68,905 lines). Closes NF-01, NF-02, NF-07, NF-08 |

The walk (harness milestone 2: the host launched against `just start`). One row per step, updated the day a result exists. "Blocked" is the e2e run of 2026-11-30, which never started the harness: its server could not take MCP port 5010, held by another session's server. The run now stages its own MCP ports (`scripts/harness/e2e/run.sh --mcp-port`, default 15010).

| # | Step | In the window (a person) | By machine (`just harness-e2e`, headless) | Scripted walk on the Windows window (`scripts/harness/walk`) | Date |
|---|---|---|---|---|---|
| 1 | Sign in | **pass on Windows 11** (the owner, 12:57, browser passkey on `localhost`, template `45d0eb22`) | blocked | scripted walk, pass at template `5740346b` and `8f9aae69` (light and dark) | 2026-11-30, 2026-12-01 |
| 2 | New session | pass (the owner, 13:08) | blocked | scripted walk, pass at template `5740346b` and `8f9aae69` (light and dark) | 2026-11-30, 2026-12-01 |
| 3 | Send | pass (the owner, 13:08; the gateway logged the request, `claude-haiku-4-5`) | blocked | scripted walk, pass at template `5740346b` and `8f9aae69` (light and dark) | 2026-11-30, 2026-12-01 |
| 4 | Stream | **fail as experienced**: the model stream opened and completed in the log, but the owner saw no reply appear and nothing move while it ran (NF-24 to NF-26) | blocked | scripted walk, pass at template `5740346b` and `8f9aae69` (light and dark) | 2026-11-30, 2026-12-01 |
| 5 | Approve (allow and deny) | not reached | blocked | scripted walk, pass at template `5740346b` and `8f9aae69` (light and dark) | 2026-11-30, 2026-12-01 |
| 6 | Model picker | not run; the list was empty until template `02b2f9ab` (14 models listed in the log at 13:05, not yet opened by a person) | not covered by the run | scripted walk, pass at template `5740346b` and `8f9aae69` (light and dark) | 2026-11-30, 2026-12-01 |
| 7 | Quit | not run | not covered by the run | not a separate frame; the walk quits the window inside step 8 | 2026-11-30 |
| 8 | Relaunch restores the session | not run | not covered by the run | scripted walk, pass at template `5740346b` and `8f9aae69` (light and dark) | 2026-11-30, 2026-12-01 |

The scripted walk column is the harness walk on the real Windows window (no person in it): frames in `C:\Users\ejb50\harness-evidence\captures\<commit>`. It shows each step drew; the owner's 2026-11-30 results in the person column stand until he walks the window again.

First launch on Windows 11 by the owner, 2026-11-30 12:07 (the Dev installer, template `759ef4c4`): the window opens. Four findings. (1) A console window opened beside it: the binary was a console program; fixed in template `405dfedb`. (2) With Rune's default renderer mode (CPU first, GPU when a device is found) letters and whole icons were missing ("Sea ch", "Ask f r a change, a r view", no Retry, no Send, no wordmark); with `HARNESS_RENDERER=cpu` everything drew. Windows now stays on the CPU renderer (template `39d61a74`) and the fault is owed upstream. (3) The installer showed the classic NSIS page and started nothing; it is now one modern progress page that opens the app (template `d7096f1e`). (4) No sign-in gate and no models: the data root held an account from the evidence run of 2026-11-28 against a scripted instance that is gone, and no instance was listening on 8080. The owner also judged the Retry and Send buttons blocky beside the rounded fields (request to theming, master plan section 11). No step of the walk was reached on that launch.

Same day, later launches (the owner on Windows, the session reading the logs): (5) the Dev default `http://127.0.0.1:8080` cannot finish sign-in, because the browser half is a passkey and WebAuthn refuses an IP address; the default is `http://localhost:8080` since template `c4438f2b`. (6) On two launches the window stopped acting after a press (a probe answered in 0.12 s and nothing followed; a typed address never left the window); it did not recur on later builds and is **unexplained**; `HARNESS_LOG=debug` and a line per effect and event are in to catch it (template `cb88cd48`, `45d0eb22`). (7) Signed in but no models: the live app built its sync with no manifest applier, so governance never took the instance and the engine had no models, no MCP server and no authorisation; fixed in template `02b2f9ab` (log: `instance applied to governance models=14 mcp=1`). (8) The owner's judgement of the signed-in window: blocky, the sidebar foot shows a dot with no words, and "still a long way from native look and feel". (9) The installer's progress bar sits at 1%: one solid-compressed file gives it nothing to count.

After the verdict (template `23d80a3b`, built on Windows and running in the installed Dev app with `HARNESS_LOG=debug`): the host's rows of the register are written and uncompiled on Linux; their state is under the table in `../architecture/05-native-feel.md` section 5.1. The walk table above is unchanged: no person has used that build. What it changes for the walk: with no folder chosen, step 2 and 3 now pass through the system's folder dialog first.

Before the walk: launch, pass on WSL (the window opened and stayed up for 25 s, nothing pressed; this host has no input tool). The Windows window has not been opened: the Dev installer is at `C:\Users\ejb50\harness-evidence\template\dist\sp-harness-dev-0.70.0-windows-x64-setup.exe` for the owner.

**The owner's verdict on the live window, 2026-11-30 13:10: not acceptable.** Seventeen defects are registered as NF-23 to NF-39 in `../architecture/05-native-feel.md` section 5.1, each with its cause, fix and owner, and the seven rows theming had marked closed are reopened. The stage does not move to its gate until every one is closed under section 6, item 6 of that file (a capture of the real Windows window, read by a person).

Harness session, 2026-11-30 22:05 (template `2b07ae97`, `e5a4f5d1`, `b5fa3d6a`, `b7043752`): functionality landed beside theming's UI work. `ui-check` green with no warning, `systemprompt-ui-desktop` tests 199 pass and 0 fail, and the lint gates report nothing in `hosts/desktop` or `scripts/harness` (83 findings fixed at the root). What is new in the live window: **Settings** is a working destination (Account with sign out and switch instance, Models with the default model, Appearance System, Light and Dark saved across launches, Shortcuts, About with build and core version and Copy diagnostics), replacing the disabled row (NF-27, host half); **Notifications** is a destination on the instance's feed (unread count, day groups, mark read and mark all read with rollback, load more, opening a session), listed only when the manifest admits it and drawn disabled with its reason when not; **per-session drafts** saved across switching and relaunch; the host half of **compact and delete** (with confirmation) and **message copy**; `--tour live --data-root <dir>` (`just harness-tour-live`) holds home, a reply mid-stream, the picker, an approval and sign-in, built from a signed-in data root through the real reducer, to `native::check` in four cells (NF-39, host half). **Walks.** At `b7043752` the home and approvals segments failed at the picker ("No models yet"): the copy's sync started and never applied the instance within the segment (no `instance applied to governance` line; `captures\b7043752`). Not reproduced: at `5740346b` (Brain wired, merged with `future`) all three segments pass, 46 frames, $0.0198 on Haiku (`captures\5740346b\sheet.png`): home, the picker choosing Haiku, a streamed reply, approve and deny, sign-in fresh and narrow. Watch item for NF-36's class: a first sync that does not land should say so in the window, not show an empty picker. `--tour live` on WSL against the full flavour: 5 scenes, 4 cells each, the native bar holds. **Brain** is a destination since `5740346b` (facts, proposals with accept and reject, filters, the open fact). Core `0f0cde4c1a`: the governor keeps a bounded decision log and `client::screen::governance::session_governance` offers a session's applied rules and decisions, so the Governance destination can be wired once the pin moves; `systemprompt_engine::VERSION` replaces the user-agent parse in About. Still not walked: Settings, Notifications, Brain in the window (the walk has no segment for them yet). Red on the merged head and not harness's: `ui-views/tests/dp/mod.rs:55` builds a `ModelSpec` without the new `provider` field.

Harness session, 2026-12-01 10:15, the destinations pass (template `f2cef642`, core `20f4fbec08`). Drive, Governance, the inbox and Brain are enabled on the full flavour (the harness entry admits `notifications`, the profile turns Brain on, `files.documents.enabled`, a `note` fact kind, an `instance-updates` stream), seeded by `scripts/harness/seed-destinations.sh`, and walked on the Windows window. Scripted walk, eight segments (`10-home 20-approvals 40-settings 50-notifications 60-brain 70-governance 80-drive 90-chrome`): **dark 8 of 8** (`captures\f2cef642-dest-dark`), **light 7 of 8** (`captures\ae2ee340-dest-light`; `90-chrome` failed on a step that was already failing at `cc08a904` and is corrected since). Seen with real rows: the inbox (three notices, Mark all read, the tab strip's unread dot, the app menu's count, Escape back to the session), Brain (four facts, a filter), Drive (the list, a preview, a comment thread with authors by name), Governance (the session named, an Allowed decision in the run that made it). Owed from this pass: Brain proposals accepted or rejected (no route creates a proposal); a rule of the person's own opening Settings from Governance; decisions that survive a relaunch and a denied call in the list; Drive's documents under their folder; a Brain fact's author by name; keys with nothing focused (window chords and page keys reach a focused element's ancestors only); `--tour live` with the two new scenes; the four red `ui-views` tests.

Harness session, 2026-12-01 07:00, run 3 (template `2a039e59`: every workspace pins core `649e3c1a34`). The owed list below is being worked as lanes, edit only, compiled at milestone 2b (D1 and D2: `ui-check`, the host's tests, `--tour live`, the Windows walk in light and dark with a segment per destination) and 2c (D3, D4, P1: the same with the reduced-motion, reduced-transparency and CPU walks, `harness-e2e`, and a fresh Windows Dev installer for the side-by-side).

| Lane | Work | State |
|---|---|---|
| D1 Destinations | Governance, Drive | **written, compiled** (template `cbe116e5`, `060fbdfe`; `ui-check` green at `852f0bc1`). Governance: the open session's rules in force and the governor's decisions, each rule opening Settings, Permissions. Drive: tree, breadcrumbs, search, sort, previews with revisions and comment threads (reply and resolve), the sync started only in a folder the person chooses. Both follow the instance's admissions and have `--tour live` scenes. Not seen in the window: the walk at `02c8c346` took its "not listed" branch for both. Runs and Schedules are not wired (owed list) |
| D2 Chrome and account | Palette, details panel, toasts, sign-out, switch instance, project switcher, `RemoveRule`, tray status, macOS menu and keymap, failed-start window, first-sync line | **written, compiled** (template `caa5e7c5`, `0b65aea2`, `b8b2242f`, `d05ce755`). Seen in the walk at `02c8c346`: the palette by chord (`90-chrome/02-palette-chord.png`) and Sign out from the palette back to the gate (`95-account.own`). Rules in the project's files are listed and cannot be removed (core writes the user's file only) |
| D5 Composer (views and host) | Attachments by dialog, paste and drop, `/` commands, `@` mentions, recall of the last message | **written, compiled** (template `3115ca8f`). No walk segment |
| D6 Sessions and transcript (views and host) | Session menu (rename, compact, delete with confirmation, close others), message copy and revert with restore, todo progress in the header, the changes list and diff page, a tab menu | **written, compiled** (template `c015831e`, `427dbec4`; two real defects fixed in `307e1ce6`). Four view tests were red in theming's `ui-test` at `849639e7` (`frame_edits` 2, `transcript_intents` 2; causes in the master plan section 11) and six host tests; not re-run. No walk segment |
| D7 Sign-in and Settings (views and host) | A desktop key-trust step (nothing trusted on first use), host-chosen settings sections, MCP servers and Agents and skills panes | **written, compiled** (template `d8bd6831`, `57fae7ca`, `5ddaae07`). The walk's Settings segment fails before it reaches a pane |
| S4-C1, device half | Local sessions published to an instance that admits them, controls taken, the record's state as one fact in the details panel | **written, compiled** (template `4f820d7c`, on core `e1f6bb82f0`). Its tests have not run; never exercised (the local profile does not admit device sessions) |
| P1 Proof | Walk segments for Settings, Notifications, Brain, Governance, Drive, the chrome and sign-out; the three accessibility walks | **written** (template `dcf77fbb`: ten segments, chord and conditional steps, `.own` data roots, `--reduce-motion`, `--reduce-transparency`). Run once in light at `02c8c346`: table below. The accessibility and dark walks have not run |

The walk at template `02c8c346`, 2026-12-01 08:33 (light, CPU renderer, 57 frames, `C:\Users\ejb50\harness-evidence\captures\02c8c346\sheet.png`):

| Segment | Result | What the frames show |
|---|---|---|
| `10-home` | pass | Home, the picker dialog, a typed message, a reply in 24 frames, the Home page and tab, a new session, narrow and wide |
| `20-approvals` | pass | The restored session, approve, a second request, deny and the denied row |
| `30-signin.fresh` | pass | The gate at full and narrow width |
| `40-settings` | **fail**, step 3 | "no part `destination-settings` is drawn"; one error frame of the session page |
| `50-notifications` | pass, "not listed" branch | Neither `unavailable-notifications` nor `destination-notifications` is a part, though the driver's state names notifications unavailable; nothing of the page |
| `60-brain` | pass, "not listed" branch | Nothing of the page |
| `70-governance` | pass, "not listed" branch | The session only |
| `80-drive` | pass, "not listed" branch | Nothing of the page |
| `90-chrome` | **fail**, step 11 | The palette opens by chord and closes on Escape; then "no part `open-palette` is drawn" |
| `95-account.own` | pass | Sign out from the palette, back to the gate |

So six of the ten segments prove nothing about their page. The cause, found by reading: at Regular width a session page draws only the tab strip, the destination rows are on the Home page, and the palette, switcher and details controls exist only in the Compact title bar. The steps were fixed in template `36543c33` (Home first; a destination neither drawn nor refused fails; the palette where the strip has no control) and the full flavour now admits device sessions. Unproven until the walk runs again at the validation pass.

Owed by the Rune host, as of 2026-12-01 08:35: what is truly left. Everything else on the earlier list is written and compiles (lane table above); none of it is kept alive anywhere else.

- **Runs and schedules** as a destination. Read on 2026-12-01 08:50 and not built: the host has no `ClientContext` (it needs the `client-runs` feature, `systemprompt-client`, a token that follows the device account, a desktop `ClientSurface`) and `ui-views/src/runs` has no run list page. What is needed is in the master plan section 11; it follows the validation pass.
- **Keyboard reach** for `TranscriptIntent::CopyMessage` and `RevertTo` (the intent-coverage gate names them).
- **MCP servers**: reconnect and sign-in from the Settings pane; both need core.
- **Composer**: image previews in the attachment chips; attachments kept across a relaunch.
- **Window**: position is not restored (Rune reports size, scale and maximised only). **R9 for Rune:** `WindowGeometry` (`window/geometry.rs`) gains `outer_position: Option<(i32, i32)>` in physical desktop pixels (`None` on Wayland), sent with `on_window_geometry` on move, and `App::position((i32, i32))` for the first placement.
- **The system accent** (theming's requests 4 and 9: the Rune fork rev and `install_with`), and theming's other host requests 1 to 8 (master plan section 11).
- **Drive**: comment authors are shown by id, not by name.
- **Sign-in**: paste-code and token sign-in, choosing among several instances. **Deep links**: parsed and tested, not acted on.
- **Proof**: a walk frame of Settings, Notifications, Brain, Governance, Drive and the chrome (table above); segments for the composer, the session menu, the details panel and key trust; `just harness-e2e`, which has not completed since the deletion; the host tests rewritten from the deleted suites that are still missing (behaviours listed in the hand-off of template `798bec04`).

The three sessions executing this stage and their path ownership are in the template checkout: `harness.md` (N-A, N-C, N-E, the deletion, core lane F3-C3), `theming.md` (N-B, N-D), `mobile.md` (the phone on the same kit).

**Gate.** Section 6 of the specification: the side-by-side script on native Windows and macOS builds, the machine checks green, every NF row closed or assigned to the deletion, and the owner's dated line below.

| Date | N1 to N13 | Signed |
|---|---|---|
| | | |

## Wave 7: the bar as machinery, and the frame

| Lane | Repo | Work |
|---|---|---|
| F3-A1 Frame views (resumed) | template | `ui-views/src/frame/**`: title bar, sidebar, session header, frame; core harness dependency in the UI workspace; `core-pin.sh --ui` |
| F3-A2 State tour (resumed) | template | `crates/ui-tour` shared by gallery and host; desktop state registry, runner, `tour.sh --states-*`, `PORTED.tsv` ledger gate, reduced-motion and compact columns |
| UX-K Kit motion and missing parts | template | `ui-components`: flyouts (menu, popover, tooltip, select, palette, toast) rise 8 pt and fade on `normal` in and `fast` out, dialogs fade in from 0.98 on `slow` (F-D26, superseding the 100/80 ms fade); `disclosure` for diff fold, code wrap, list rows; `panel` for the sidebar and details panel; instant hover and press colour on pressables; one quiet `Surface` on the theme's `corners.surface`; toast queue with timeout and undo; command palette on `Combobox`; skeleton shapes per row kind; split pane wrapper; size-class helper. Each with stories and `motion_gate` tests |
| UX-G Gates and audit tool | template | `extensions/ui/tools/motion-audit`: runs scripted flows, records `MotionTrace` and frame statistics, scores U1, U2, U4; `budgets.json` that only tightens; new rule kinds for U7 and U9 in `ui-tour`; intent-coverage and state-completeness gates with self-tests; all wired into `gates=(` and `ui.yml`. Measures the (m) numbers on the hosted runner and freezes them |
| F3-C0 Core models | core | size class, window restore, the three `From` impls in `members::brain`; theme: the motion tokens of `../architecture/03-motion.md` section 2 for the web as well, with no overshoot; the surface and radius tokens the kit needs |
| F1a-B6 Compose tokens (resumed) | template | as planned |

F3-A1 also takes a `compact` flag from a size-class value. F3-A2 builds `crates/ui-tour` with the reduced-motion column (the runtime has `set_system_reduced_motion`) and the state-completeness ledger. Owned paths: F3-A1 `extensions/ui/crates/ui-views/src/frame/**`; F3-A2 `extensions/ui/crates/ui-tour/**` and `extensions/ui/hosts/desktop/tour/frame/**`; UX-K `extensions/ui/crates/ui-components/**`; UX-G `extensions/ui/tools/motion-audit/**` and the new `scripts/check-*.sh`.

Then F3-A2 phase 2: frame states (tour rows 04, 27 to 29, 39, 40) with loading, empty, error and offline rows, keyboard-only flows.

**Gate.** U1 to U11 green for the frame group in the pinned image, hosted; UX-G has measured and frozen the (m) numbers in `budgets.json`; the broken fixtures (a popped overlay, a 60 pt row, an unbound intent, a screen with no loading state) each fail their gate; contact sheet and clips on the status page; owner sign-off (U12).

## Waves 8 to 11: one screen group per wave, three lanes each

Each wave has a Views lane (`ui-views/src/<group>/**`), a States and flows lane (`hosts/desktop/tour/<group>/**`: every old tour row, the missing states for U5, scripted keyboard flows, audit scripts) and one web console lane in parallel.

| Wave | Desktop group | Web console lane |
|---|---|---|
| 8 | Transcript and composer | W1: checks on every template (design language, density at four widths, axe light and dark), duration lint |
| 9 | Docks and pickers | W2: command palette and shortcut sheet; skeletons shown on every list and detail |
| 10 | Settings, sign-in, governance, notifications | W3: view transitions list to detail; optimistic updates with undo |
| 11 | Drive and Brain | W4: container queries and anchor positioning replace the scattered breakpoints; phone and tablet layouts |

Tour rows per group: transcript and composer 5 to 7, 11, 17, 30, 33, 36, 41 to 43, 46; docks and pickers 8, 9, 12, 31, 32, 35, 38; settings group 1 to 3, 13 to 15, 19 to 21; Drive and Brain 16, 25, 26. Rows found in no group go to the nearest wave in its brief.

**Gate per wave.** The group's rows in the old tour marked ported; U1 to U11 green for the group; the console lane's checks green in e2e (`just e2e --project chromium`); owner sign-off on the sheet and clips.

## Wave 12: F3-Z, serial

The deletion lane was done early, inside F3-N: the GPUI shell was deleted on 2026-11-30 (template `798bec04`, `1e4b19a5`; F-D24, F-O6). F3-Z1 and F3-Z2 remain.

| Lane | Owned paths | Work |
|---|---|---|
| **F3-Z1 Motion audit** | `extensions/ui/tools/motion-audit/**` | Whole-app audit over every transition in `../architecture/03-motion.md` |
| **F3-Z2 Reduced-motion matrix and cross-group flows** | `extensions/ui/hosts/desktop/tour/reduced/**`, `tour/flows/**` | Every state under reduced motion; first run to first answer; approve, deny, retry; offline and back |
| **F3-Z3 Deletion** (done 2026-11-30, template `798bec04`) | `extensions/harness/{views,shell,shared,theme}/**`; `deny.toml`; `extensions/harness/Cargo.toml` | Deleted the GPUI crates and every gpui dependency; drop the nine toolkit advisories; G6 hard for gpui; installer and Harness workflow build the Rune host |

**Gate.** For F3-Z3, met on 2026-11-30 by the harness session's deletion and evidence: `grep -r gpui` finds nothing outside history; `cargo deny` passes without the nine advisories; the installer starts the Rune host on Windows (harness session's evidence run).

## Stage gate (L2)

- G1 to G10 and U1 to U11 over every desktop state: light and dark, both brands, regular and compact, reduced motion.
- The S2 suites, unchanged.

## Exit criteria

1. Stage gate green at one commit.
2. `rg gpui extensions/ Cargo.lock` returns nothing.
3. No tour state is manual except one only a pointer or a menu held by a person reaches; each has its reason.
4. Each wave has the owner's dated U12 sign-off line below, every rubric line at 8 or more.

## Sign-off (U12)

| Wave | Date | Scores | Signed |
|---|---|---|---|
| 7 | | | |
| 8 | | | |
| 9 | | | |
| 10 | | | |
| 11 | | | |

## Debt removed

105 view files importing the toolkit directly; the nine toolkit advisories in `deny.toml`; the tour's manual states; the design note saying views name toolkit types only through `shared`.

## Decisions reserved to people

- U12 per wave. The GPUI deletion timing (F-O6) was settled by F-D24; the shell was deleted on 2026-11-30.
