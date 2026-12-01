# The future programme: master plan

> **Not current functionality.** Everything under `documentation/future/` is work on the `future` branches of core and the template. Nothing here is shipped.

This page is the single entry for the three programmes on `future`: **harness** (the desktop agent and the retirement of the bridge), **mobile** (phone apps from the same extension) and **front end** (one theme source and one way of writing screens, called theming below). It says where each stands, what blocks it, what the owner must decide and what happens next. Detail lives in the three sets it links to; when this page and a stage file disagree, fix this page.

State as of 2026-11-30 10:30 UTC, with the iOS and macOS rows of 21:45 UTC (template `0a5c04a8`); the harness session's rows as of 2026-12-01 06:45 UTC (milestone 2 run: host compiled and tested, the Windows walk green at template `5740346b`). Update this page in the commit that closes a stage or changes a blocker.

## 0. First priority: the desktop must feel native

On 2026-11-30 the owner ran the harness beside a native reference app (OpenCode's desktop app) and judged ours "a toy". Two separate causes:

- **The build that works is the old one.** The `harness` binary is the GPUI shell lifted from the harness repository: stock blue, a system fallback font, overlapping picker rows, a generic taskbar icon, a pointer that never changes. It is the only build wired to an instance.
- **The build that was designed is not wired, and was designed to the wrong bar.** The Rune screens run on fixtures only, and the UX bar asked them to animate every state change with flights, staggers and rolling figures, to box key hints inside controls and to decorate every surface.

The same two builds explain why "one harness has Drive and Governance and the other does not": the GPUI shell shows those destinations only when the instance admits the extensions (the local `full` flavour admits none, so they are hidden without a word), while the Rune example draws them from fixture data. *(Superseded, 2026-11-30 evening: N-E made the local flavours admit drive, brain and governance. The Rune desktop host still hides them because its live window wires none of them (`hosts/desktop/src/live/destinations.rs`), not because of the flavour.)*

**Decision F-D23: native feel comes first, for desktop and phone.** The standard is [`frontend/architecture/05-native-feel.md`](frontend/architecture/05-native-feel.md): twelve rules (N1 to N12), the only motion allowed, 22 registered defects, and a side-by-side validation on native Windows and macOS builds signed by the owner. Stage **F3-N** ([`frontend/stages/f3-desktop-screens.md`](frontend/stages/f3-desktop-screens.md)) runs before the remaining desktop waves.

**The owner's review of the first live window, 2026-11-30 13:10: not acceptable.** The Rune window now runs on Windows against a real instance (sign in, new session and send pass), and the owner judged it "upsettingly bad", "very blocky" and "a long way from native": two header rows, nothing moving while a reply runs, a hand-made sidebar, square outlined controls, a lone dot where the account and settings should be. Seventeen defects are registered as **NF-23 to NF-39** in [`frontend/architecture/05-native-feel.md`](frontend/architecture/05-native-feel.md) section 5.1, each with cause, fix and owner; the seven rows theming had marked "closed in the views" are reopened, because none was ever looked at in the real window. **This register is the first item of section 6 for the theming and harness sessions, ahead of everything else, and is reviewed at every milestone until it is empty.** The root cause is in the proof, not in any one view: every gate read the element tree of fixture hosts and none ran the installed app or looked at pixels (NF-39); section 6 of the native-feel file now requires a capture of the real Windows window before any row closes.

**Decision F-D24: one app, nothing interim.** Nothing has been released, so there is one desktop harness and one mobile app, both drawn by Rune. The GPUI shell is deleted inside F3-N and the Compose app module by module as its replacement lands; neither is patched, and no placeholder asset or half-wired destination is committed.

**Decision F-D26: Fluent-native with signature moments (2026-11-30, the owner).** The native bar is Fluent: WinUI motion tokens (83, 167, 250, 333 ms; decelerate in), Mica Alt as the window ground on Windows 11, Acrylic on every transient surface, connected animations and first-show staggers within bounds, and a closed list of four signature moments (thinking shimmer, aurora wash, arrival glow, drop target), each off under reduced motion, reduced transparency and the CPU renderer. It replaces "still by default" (`05-native-feel.md` N1, N2, N5, section 4). Judged side by side against Windows Settings, Terminal, OpenCode and the Claude desktop app. The model-picker redesign folds into it; live destinations (stage E) come after.

**Execution.** Three sessions run in parallel on `future`, each with a brief in the template checkout that fixes its lanes, its paths and its few validation milestones: `harness.md` (the one real native window, first run, the shell's deletion, core lane F3-C3, then S4), `theming.md` (the quiet kit, the views, the proof rewritten), `mobile.md` (the phone shell and host, the port, distribution, proof). Each keeps its own rows of this page current as it works.

## 1. Where the code is

| | Core | Template |
|---|---|---|
| Branch | `future` | `future` |
| Head | the commit that carries this page | the three sessions push through the day; the harness session's rows below were written at `759ef4c4` (core `a04a9c9ae3`) |
| Work on any other branch | none | none |
| Core pin | n/a | every workspace (root, tests, mobile, UI) and `bridge/CORE_REF`: `e03e8fb98c`, since template `89830d70` (2026-11-30). `scripts/core-pin.sh --check-one` holds. Mobile asks for `4e93908798` or later (section 11); a pin move rewrites four lockfiles, so it waits for the validation freeze to lift. The shell group is gone with the shell |

Every lane branch and lane worktree of the three programmes was merged and removed on 2026-11-30. Work starts from `future` and lands on `future`. The template pins one core rev everywhere, so the UI workspace builds against the screens crate. The GPUI shell is deleted (template `798bec04`): `extensions/harness` holds the brand crate alone, and the one desktop app is the Rune host, `extensions/ui/hosts/desktop`, binary `harness`.

Local checkouts: core `/var/www/html/core-future`, template `/var/www/html/template-future`. Evidence: `/var/www/html/lanes/evidence-{h,m,f}`. Lane briefs and reviews: `/var/www/html/lanes/tools`.

## 2. The three programmes at a glance

| Programme | Stages | Current stage | One-line state |
|---|---|---|---|
| Harness | S0 to S9 | **S3 and S4**, in part | The harness repository is lifted into core and the template and proven at parity (S0 to S2). Sandboxed mode works on Linux; Remote exists and is off by default. Composition, the bridge split, packaging and handover (S5 to S9) are not started |
| Mobile | M0 to M5 | **M3**, Android | As of 2026-11-30 12:50 UTC the one Android app is drawn by Rune and runs on the emulator: sign-in, home, approvals, inbox, chat, runs and schedules are ported and their Compose modules deleted. Documents and preferences are not started. Type-checks and installs only: no test, lint or scenario run yet. **iOS, since 2026-11-30 21:10 UTC (template `0a5c04a8`): the Rune phone runs on the simulator.** `extensions/mobile/ios` is a UIKit shell over the `systemprompt-ui-ios` host drawing `crates/ui-phone` on live `systemprompt-mobile` state: sign-in (pairing and key trust), home, chat, approvals, runs, inbox, documents and preferences. Schedules, push, camera scan and dictation are missing on iOS, and no real iPhone has run it. The two phones draw different shells (decision F-D27, section 3). Distribution and proof (M4, M5) are written and not run |
| Theming | F0 to F8 | **F3-N**, native feel | The theme source, the kit and the web console are in. Lanes T1 to T7 of F3-N (the quiet kit, the views, the proof, the views off the engine, the specification) are on `future` at template `a909b3a7` and compile with both hosts; `ui-test` is 576 pass, 0 fail, and the state sheet under the new bar is rendered and read (six frame defects in a fix round). The desktop screens are unsigned until the side-by-side gate |

How they depend on each other:

```
Harness  S0 ─ S1 ─ S2 ─ S3 ─ S4 ─ S5 ─ S6 ─ S8        S7 beside S3..S6, S9 after S5
                        │    │    │
                        │    │    └─ S5 manifest sync, S5-C2b ─► F6 runtime themes
                        │    └─ S4-C2 second-client scenario ─► phone chat (P4)
                        └─ execution modes ─► the phone is a Remote-only client
Theming  F0 ─ F1 ─ F2 ─ F3 ─ F8
                    └─ F5 Android on Rune ─ F6          F7 iOS: gate met on the simulator
Mobile   M0 ─ M1 ─ M2 ─ M3 (= F5 on Android, phases P0 to P5) ─ M4 (P6) ─ M5 (P7)
```

## 3. Stage boards

State words: **done**, **in part**, **blocked**, **not started**. "Waits on a person" means the machine work is finished.

### Harness ([set](harness/README.md), [stages](harness/stages/overview.md))

| Stage | State | What is left |
|---|---|---|
| S0 Foundations | done | Merging host `harness` to `next` is the owner's decision |
| S1 Lift | done | Archive the harness repository; hand the second brand to its install (owner) |
| S2 Parity and proof | done, waits on a person | A macOS evidence run; a person looking at the captures |
| **S3 Execution environment and sandbox** | **in part** | macOS backend (waits on O18); the shell's mode selector (five items owed first); conformance on both backends; scenarios in both local modes; the review; 51 ledger rows |
| **S4 Remote and the session record** | **in part** | Local publish and control (S4-B3); clients on the stream (S4-C1); Remote scenarios (S4-C2); schedules (S4-C3); memory (S4-C4); two reviews; nine items owed before Remote may be on by default; 110 ledger rows |
| S5 Device composition | not started | Needs S4. S5-C2a (theme data) already landed through the front end |
| S6 Bridge split | not started | Needs S5 |
| S7 Platforms, packaging, signing | in part | Wave A in; wave B in for Linux and macOS (no menu-bar item, O11); wave C needs S6 |
| S8 Fleet handover | not started | Needs S6, S7 |
| S9 Server half and orchestration | not started | Needs S5 |

### Mobile ([set](mobile/README.md), [phone plan](mobile/phone-experience.md))

| Stage | State | What is left |
|---|---|---|
| M0 Foundations | done | iOS binding done (template `e79f479a`, then `0a5c04a8`): the Swift is generated from the host's own static library, so there is no XCFramework |
| M1 Core server | done, behind the Remote switch | Six medium review findings, owned by harness S4 |
| M2 Shared core | done | The iOS platform module runs on the simulator: Keychain, discovery and pairing restore pass in `BindingSmokeTests` |
| **M3 Native apps** | **in part** | See the phases below |
| M4 Build and distribution | written, not run | Phase P6; first run at mobile milestone 3 |
| M5 Parity and proof | written, not run | Phase P7; the chat and runs tour parts still describe the Compose screens |

M3 on iOS, since 2026-11-30 21:10 UTC (template `5fb6cb5d`..`0a5c04a8`, `344afa6f`): the app in `extensions/mobile/ios` is the Rune phone. A UIKit shell mounts the `systemprompt-ui-ios` host, which draws `crates/ui-phone` on live `systemprompt-mobile` state. Live: sign-in (address, pairing code, key trust), home, the drawer, chat (start, send, stop, retry), approvals (allow, deny, for the session), runs (cancel, steer), inbox, documents and preferences. Open: a Schedules route; camera scan, dictation and the push token (`hosts/ios/src/phone.rs`, empty hooks); browser sign-in uses `UIApplication.open` rather than `ASWebAuthenticationSession` and is untested; the iOS CI job builds and lints but does not test. Run on 2026-11-30 21:49 UTC: unit 13 of 13 pass; UI 1 of 3, the two phone tests failing because the app restores a saved session and opens on home rather than sign-in (a test-isolation fault, `mobile/phone-experience.md` section 8); `mobile-ios-check` clean. F-D27: Android moves onto `ui-phone`.

M3 on Android is carried by front end F5 and runs as phases:

| Phase | State | Note |
|---|---|---|
| P0 Compose baseline | done | Seven features on `future`, now at core `e6f8b2f83b` |
| P1 Spike conditions | done | (a) and (c) closed by evidence; (b) closed by the owner on 2026-11-30: the layout proof is accepted, a real-phone check stays an F5 exit criterion |
| **P2 Phone shell** | **done: mobile milestone 1 passed, 2026-11-30 11:26 UTC** | Lane M-1 is on template `future` in four passes (`d4b977b4`, `f35471a8`, `7ff9b006`, `0ddf3c99`): `:app` is the Rune host, so there is one APK and one application id; the Compose shell, the splash and 22 Compose tests are deleted; the shell has the drawer, system Back, insets, the destination seam and its registry, and no destination yet. The Compose feature and design modules stay in the tree, frozen and out of the Gradle build, until the lane that replaces each deletes it. Milestone 1 at template `1d56eaac` plus two fixes: the owner let mobile move every pin to core `ce8c6cdada` and take the last B1 lines out of the views' and the kit's manifests; `cargo ndk check` of the host for x86_64 was green with no warning on its first run; `just mobile-android-install` built both ABIs (arm64, x86_64), generated the bindings, and went green after one Kotlin warning and one launch fault (the sign-in was opened before the app). On the emulator the Rune shell launches, the toggle opens the drawer, system Back closes it, rotation re-lays it out and it follows light and dark. Captures: `/var/www/html/lanes/evidence-m/milestone-1`. Seen and open: the system status bar is not drawn over the app and the top inset reads as zero on this image; a capture taken inside the first second of a state change is blank |
| P3 Approvals and runs | approvals on Rune, compiled and installed 2026-11-30 12:00; runs being written | The approval card and dock bind after small requests; the queue and recent-decisions page has no shared view; runs are the area furthest from bindable (no fold from session events to the transcript, no schedules, outputs or start views). Requests in section 11. Runs move beside chat, since both wait on the same fold |
| P4 Chat, sign-in, home | sign-in gate and home on Rune, compiled, installed and seen on the emulator 2026-11-30 12:00 (signed in by pairing code to the scripted instance; home is the empty conversation); chat being written | Needs harness S4-C2. Chat waits on the transcript fold; the sign-in view draws welcome, instance and success only; home waits on decision 16. Requests in section 11 |
| P5 Inbox, documents, preferences; Compose removed | inbox on Rune, compiled and installed 2026-11-30 12:00; documents and preferences not started | Live re-theme needs F6. Inbox goes first of all destinations because its list, loading, empty and error states bind to the shared view as it is: the binding and its feed are being written, and it is registered (and the Compose module deleted) only when the push, mark and resolve states have a slot. Documents needs a comments view; preferences needs host-chosen sections. Requests in section 11 |
| P6 Distribution (M4) | in part, not compiled | Lane M-2 on template `future` in three passes (`51253182`, `958a2bb5`, `8aef1182`): one native library, a `phone` cargo profile, signed release build from an untracked keystore, a dry-run release job, the managed-configuration schema, a script that installs the release APK from the instance on a wiped emulator. First run at mobile milestone 3; names, icon and signing accounts are decision 10 |
| P7 Proof (M5) | in part, not run | Lane M-3: the 28 scenarios as data with one runner (core `634fdf3d28`); the parity gate and the device tour hold the Rune app (template `0aeae8b6`). First run at mobile milestone 2. Scenario 2 (passkey) cannot run: the instance has no ceremony |

### Theming ([set](frontend/README.md), [stages](frontend/stages/overview.md))

| Stage | State | What is left |
|---|---|---|
| F0, F1a, F1b Pin, theme source, `ui-theme` | done | Scene and stagger CSS variables once the template pins the core head |
| F2 Components and gallery | done | `Banner` and `Badge` can now be deleted (lane V1 landed) |
| **F3-N Native feel** | **in progress, first** | **Fluent overhaul (F-D26), 2026-12-01, template `8f9aae69` on `future`:** sections 0 to 5 of the plan landed and walked on the real Windows window in light and dark (`captures\8f9aae69-fluent`, `-dark`, all segments pass): Mica Alt ground, Acrylic picker, dialogs and permission request (per-element system Acrylic does not draw, R9; Rune's in-window blur over Mica instead), Fluent motion tokens and helpers, connected title flight, Home stagger, message entrance, tab layout spring, Fluent type ramp, and shimmer, aurora and arrival glow through a rune-fx compositor in the host. Open: drop-target wiring, the system accent (fork patch R9), the picker grouped by provider (core field in), tab context menu, transcript hover actions, Mermaid, tray status, the reference captures and side-by-side sheet, the reduced-transparency, reduced-motion and CPU walks, the arrival glow lingering and a heavy dark aurora. Earlier: Opened 2026-11-30. Theming session: T1 kit motion (`50dd2c64`, `d7ebd1a0`), T2 chrome, surfaces and theme (`abe746aa`, `c871056d`; the web console's tokens are byte-identical; F-D25 is the one constant `NOTCHED_SURFACES` in `ui-theme/src/fixed.rs`), T3 frame, conversation, composer, pickers and docks (`6940b97d`, `66f83bb3`, `2fa8c551`, `954d857e`), T4 sign-in, settings, governance, notifications, Drive and Brain (`0289d584`, `3562f41c`, `2e21ea46`), T5 proof (`b0e8d98c`, `3fbba54d`: tree rules N1, N3, N6, N8; the audit fails on motion outside section 4; `KNOWN.tsv` 233 to 187), T6 views off the engine (`7addfc33`, `f1a4a122`) and T7 specification (core `2e17b5c27f`) are all on `future`; still by default is structural (`44b18cb4`). Milestone 1 ran on 2026-11-30: `ui-check` green with no warning, `ui-test` 576 pass and 0 fail, the state sheet rendered and read; the sheet's six frame defects are fixed (`63e5e67f`). Milestone 2 ran in part: expectations re-recorded and the tour check taken from 1006 failed assertions to 5 over 1512 cells, the ledger from 187 to 98 (template `62f9e81a`); `--states-check` and `preflight-static` are held, because the owner's review of the installed Windows build (NF-23 to NF-39, `05-native-feel.md` section 5.1) comes first and changes what the tour records. On `future` at template `5859e2b2`, compiled and tested, none closed: NF-23, NF-24, NF-25, NF-27 (foot), NF-28 to NF-34 and the NF-39 checks. Next: the host wiring in section 11, a Windows capture from the harness session per row, then milestone 2 again (the tour's expectations are stale after this round) and milestone 3 (B1). Lanes N-A, N-C, N-E and the side-by-side gate are the harness session's |
| F3 Desktop screens | in part, paused | Proof is red: 233 dated known failures, all ten motion-audit flows fail, tour expectations not re-recorded; 25 of 58 old tour rows ported; the review's gaps (governance line in the header, a real inspector, streaming design, Wide layout, large text); a second review; the owner's sign-off per wave (U12); then wave 12 deletes the GPUI shell |
| Web console | done | Six layout waivers on pages with no seed data |
| F5 Android on Rune | in progress | B1 is closed (mobile, template `1d56eaac`). Seven of nine phone areas are on Rune (mobile phases P2 to P5); documents and preferences are left |
| F6 Runtime themes and forks | not started | Needs F5 wave A and harness S5 |
| F7 iOS | in part | Gate met on the simulator without forking Rune (template `docs/ui/ios-spike.md`, verdict PASS): text input with marked text, the accessibility tree and the keyboard are bridged in `hosts/ios`. The app is the Rune phone (`0a5c04a8`). Open: the L2 stage gate, a signed VoiceOver and keyboard pass on a real iPhone, push, scan, dictation and Schedules |
| F8 Close | not started | Needs F3, F5, F6 |

## 4. Blockers

| # | Blocker | Blocks | Unblocked by |
|---|---|---|---|
| B0 | **The desktop does not feel native, and no build is both real and good** (22 defects, `frontend/architecture/05-native-feel.md` section 5) | Every front-end and phone stage; any demo | Stage F3-N: one real Rune window, the quiet kit, the native host, the proof rewritten, a working first run; then the owner's side-by-side sign-off. **State, 2026-11-30 10:55:** the one real window, the native host and the first run are written and compile (Linux and Windows); a Windows Dev installer is built; the window has opened once, on WSL, with nothing clicked. Not proven anywhere yet: a real sign-in, a streamed reply, an approval, the picker, quit and relaunch, the tray, the Windows window itself. The walk table in `frontend/stages/f3-desktop-screens.md` has each step **Harness, 2026-12-01 06:45:** the live window has Settings, Notifications, Brain, per-session drafts, compact and delete, message copy and `--tour live` (template `2b07ae97` to `5740346b`); the Windows walk is green at `5740346b`; Governance waits on the pin move to core `ad410d65eb` (its screen model). No NF row is closed: each waits on the owner's read of a capture |
| B1 | `ui-views` depends on the engine, so it does not build for Android | P2 to P5, all of F5 | **Core half done and pinned**: lane F3-C3 is on core `future` (`82addc82c9`, table in `harness/f3-c3-moved-paths.md`), it compiles in the root build, and the template pins it (`b3529a40`). **Closed 2026-11-30 14:27** (theming milestone 3, template `55b2aed7`): the three old dependency lines are out of `ui-views/Cargo.toml`, `just ui-check` is clean and `cargo check --locked -p systemprompt-ui-views --target x86_64-linux-android` passes. The Android check needs the NDK's clang and `llvm-ar` on the path for the C dependencies (`CC_x86_64_linux_android`, `AR_x86_64_linux_android` from `$ANDROID_HOME/ndk/<version>/toolchains/llvm/prebuilt/linux-x86_64/bin`); without them it stops in `blake3`'s build script |
| B2 | The unified template head is not green | Trust in every later gate | Section 5 lists each red check; step 1 of section 6 |
| B3 | Desktop screens are below the bar and unsigned | F3 close, GPUI deletion, F8 | The measured debt, a second review, then U12 |
| B4 | Remote is off by default with nine items owed | Any phone session against a real instance; S4 close | Harness S4 follow-up lanes |
| B5 | A Mac is in the loop for the simulator only (since 2026-11-30, an x86_64 Mac with Xcode 26.3) | A real iPhone (device VoiceOver, APNs delivery, F7 exit), the macOS side-by-side sign-off (F3-N), the macOS sandbox (S3, O18) | A person with an iPhone and a signing identity; the owner on the Mac for the side-by-side script |
| B6 | No real phone | F5 exit (TalkBack, keyboard), push delivery, every performance figure | A person with an Android device |
| B8 | The shared views lacked states and whole views the phone contract needs (mobile's screen mapping, section 11) | P3 to P5 | **Mostly closed by mobile on 2026-11-30** (the owner ruled mobile writes them): load states, the fold, the approvals list, sign-in stages, schedules, outputs and the start sheet are in. Left: the document comments view, host-chosen settings sections, and what the server does not send (the holding rule, the decider's name) |
| B7 | Rune limits at the pin: no finger velocity on release, no drag-driven flight, no predictive back. (A menu-bar item is not one of them: read in source on 2026-11-30, Rune at `7b4354bb` has a status item on macOS, a StatusNotifierItem on Linux and `Shell_NotifyIcon` on Windows, and the host uses it; unproven until the first run) | Parts of the phone gesture design; O11 | Upstream requests, or a pin bump (`just ui-rune-bump`) |

## 5. Validation of the unified heads

One local pass on template `6e9c8e6a`, 2026-11-30. A red row is a next step, not a reason the work is off `future`.

| Check | Result | Note |
|---|---|---|
| `just preflight-static` | green | All 50 source gates. First run failed on one file over the 300-line ceiling (`frame/window.rs`, from lane V1); split in `6e9c8e6a` |
| `just mobile-android-check` | green | Parity gate, lint, ktlint, detekt, JVM tests. The failure that parked the re-pin was two over-long lines and three ktlint layout findings; fixed |
| `just ui-check` | green, no warning, 2026-11-30 10:50, template `1d3dc95d` (theming milestone 1, first command) | The whole UI workspace including both hosts type-checks |
| `just harness-check` | green, 2026-11-30 10:08, template `f9aeb4b9` (harness milestone 1) | The brand crate and its tests; the shell is deleted |
| `just build` | green, 2026-11-30 10:08, template `b3529a40` plus the lanes pushed during the run (harness milestone 1) | Root workspace at core `2769c63d00`, 12 minutes: core lanes F3-C3 and H4 (discovery, the manifest refusal, `admin bridge enable-harness`) compile on the server side. The desktop host compiles since: next four rows |
| Desktop host type-check and debug build | green, 2026-11-30, template `759ef4c4`, core `e03e8fb98c` (harness milestone 2, in part) | `hosts/desktop` library, binary and tests type-check with no warning on Linux and for Windows; the debug `harness` built on WSL in 3 minutes. The host's tests were not run |
| Window smoke on WSL | passed for 25 s, 2026-11-30; nothing was clicked | The window opened and stayed up. Seen in the log: Wayland refused and the X11 fallback taken (NF-18), the CPU renderer chosen (NF-19), "the UI is drawn in the embedded brand family family=Open Sans" (NF-06), the desktop entry and the icon written (NF-03). The tray was not made: the shell that ran it has no D-Bus session bus. This host has no input tool, so no control was pressed and no sign-in tried |
| Windows Dev installer | built first try on the owner's machine, 10 minutes, 2026-11-30 | `C:\Users\ejb50\harness-evidence\template\dist\sp-harness-dev-0.70.0-windows-x64-setup.exe`, 15.6 MB. Not installed and not launched by the session: that is the owner's five-minute check (section 6, step 1a) |
| `just harness-e2e` | **blocked, not failed**, 2026-11-30 | Its server could not take MCP port 5010, held by the server another session runs from `template-future`; the harness never started, so sign in, send, stream, allow and deny are unproven against a live instance. The run now stages its own MCP ports (`--mcp-port`, default 15010); one run is owed when the validation freeze lifts |
| Desktop host, `ui-check` and its tests | green, 2026-12-01 01:06, template `5740346b` before the merge (harness milestone 2) | `systemprompt-ui-desktop`: 196 unit and 8 integration tests pass; the lint gates report nothing in `hosts/desktop` or `scripts/harness`. The merged head is red in one `ui-views` test (`tests/dp/mod.rs:55`, `ModelSpec` without `provider`), not harness's |
| `--tour live` on WSL | green, 2026-12-01, template `5740346b` | Signed-in data root on the local full flavour; home, a reply mid-stream, the picker, an approval and sign-in, 4 cells each, every native rule holds |
| Windows walk (`scripts/harness/walk`) | **green, 2026-12-01 01:14, template `5740346b`** | All three segments, 46 frames, $0.0198 on Haiku: home, picker, a streamed reply, approve and deny, sign-in fresh and narrow (`C:\Users\ejb50\harness-evidence\captures\5740346b\sheet.png`). The walk at `b7043752` failed once at the picker with no models (the first sync did not land in the segment) and has not recurred. Settings, Notifications and Brain have no segment yet |
| Hosted Harness workflow | green, template `759ef4c4` (run 46400911628) | Windows: release build, installer, test install. Linux: release build. macOS: release build and app bundle. The first hosted macOS and Windows builds of the Rune host. The other four template workflows on that head were cancelled by later pushes or failed in Mobile (not the harness session's) |
| `just ui-tour --check` on the host | not run | The gallery binary does not link on this WSL host (no `libxkbcommon`); the tour runs in the pinned image (`just ui-tour-container`) |
| Desktop tour in the pinned image (theming milestone 2) | `--states-update` and `--states-check` green, 2026-11-30 14:22, template `55b2aed7` | 63 states, 1512 cells, every tree assertion holds, with the NF-39 rules in (one loop during a run and none otherwise, desktop bars and rows at most 36 pt, no card round the content, no outlined button, interface text in the platform face and only the wordmark in the brand face) and the `check-control-shape` gate clean. The ledger is 80 known failures (187 this morning); a known row counts as holding only when its rule ran. `just preflight-static`: every source gate passes for theming's files except one intent (`TranscriptIntent::DenyWithFeedback`, touch only by design, wants a decision); the lint gates stay red on about 330 findings in `extensions/ui/hosts`, `extensions/harness`, `ui-phone` and the phone views (inline comments 271, discarded results 29, intent coverage 17, the rest single figures), which are the harness and mobile sessions'. No NF row is closed by any of this (section 6, item 6) |
| Tests (`harness-test`, `ui-test`, `mobile-android-test`, root tests) | not run | Type-checks and static gates only in this pass |
| `just ui-test` | green, 2026-11-30 14:17, template `55b2aed7` | Whole workspace: 775 pass, 0 fail |
| Android emulator | attaches, proven twice on 2026-11-30 (lane M-4, template `e3185eda`) | `just mobile-android-emulator` boots the emulator and adb attaches. The earlier failure was Docker Desktop's VM, which does not pass KVM through to the container, not `/dev/kvm` permissions alone. The Rune app installs and runs on it (mobile milestone 1, 11:26 UTC). uniffi's `--library` generation works; armv7 is dropped; `adb root` for the release-install script is unproven until milestone 3 |

Hosted runs: template `20057c28` (the merge, before the fixes): Mobile failed (the ktlint findings above) and Harness failed; Gates, UI and Flavours were superseded. Runs on `6e9c8e6a` were queued when this was written. Core `b0ab6ebbb3`: Quality and Supply Chain failed (Supply Chain is the known advisory, decision 5; Quality unread); CI queued. Reading these is step 1.

## 6. Next steps, in order

0. **Urgent, before anything else in F3-N: the live-window register, NF-23 to NF-39.** Theming: NF-23 (the bar as a drag region), NF-24, NF-25, NF-28 to NF-34, and the new checks of NF-39. Harness: NF-23 (the flag, once the bar is ready), NF-26, NF-27, NF-35 to NF-38, and the live host under the tree rules. Each fix is shown to the owner as a capture of the installed Windows build; the owner is asked for nothing else on the desktop until the register is empty.
1. **Stage F3-N, native feel, to its signed gate.** Five lanes: N-A one real Rune window on a live instance (frame, conversation, composer, picker); N-B the quiet kit (motion removed, icons with tooltips, one surface language, anchored popups); N-C the native host (icon, tray, pointer, embedded fonts, Wayland and software paths, Windows and macOS installers); N-D the proof rewritten to the native bar; N-E a first run that can sign in. The GPUI shell is deleted inside this stage. Step 5 is paused until it is signed; the phone port (step 7) runs beside it on the same kit. **1a, the owner, five minutes:** install the Windows Dev build named in section 5, pin it, launch it with a local instance on 8080 (`just start`, then `systemprompt admin bridge enable-harness --user-id <you>`) and try sign in, send, approve; what breaks is the harness session's next fix list. **1b:** one `just harness-e2e --no-build` once the validation freeze lifts, the only machine proof of sign in, send, stream, allow and deny. Harness S4's nine items (step 6) open only after 1a and 1b pass.
2. **Make `future` green.** Re-record the desktop state tour (`bash scripts/ui/tour.sh --states-update`), read the diff, delete the `KNOWN.tsv` rows that now hold; fix whatever section 5 shows red; read the five template workflows and the four core workflows on the heads above.
3. **One core pin.** Move every template workspace to the core head with `just core-pin` and `scripts/core-pin.sh --ui`, so the UI workspace sees the screens crate.
4. **Unblock the phone (B1).** Core lane F3-C3; `ui-views` onto `systemprompt-screens` only; the Android host back onto `ui-views`; then open P2.
5. **Desktop to the bar (B3), re-read against the native bar.** The ten motion-audit flows; the known failures; the review's five headline gaps; a second independent review; then ask for U12.
6. **Harness S4, then S3.** The nine items before Remote is on; S4-B3 and S4-C1 to C4; the S3 conformance and scenario lanes; the macOS backend once O18 is confirmed.
7. **Phone port, P3 to P5**, to the native bar's section 7, each closing with the Compose module deleted. State 2026-11-30 12:50: seven areas ported and on the emulator. Next, in order: the defects seen on the phone (inbox stuck on loading rows, long time spans, eight filter chips in the drawer, home's composer centred, the dead model chip, unlabelled foot destinations); then documents and preferences; then milestone 2 proper (`just mobile-android-check`, the scenario run, the tour files for chat and runs).
7a. **iOS and one phone shell (F-D27).** Port Schedules into `crates/ui-phone`; a host bridge trait for scan, dictation, push token and notification routes, implemented by `hosts/ios` (AVFoundation, `SFSpeechRecognizer`, APNs registration, `ASWebAuthenticationSession` for browser sign-in) and by `hosts/android`; Android onto `ui-phone`, then `ui-views/src/phone` and the feeds deleted; one XCUITest per destination against the scripted instance; the `mobile.yml` iOS job runs the tests. Then a real iPhone for the F7 exit.
7b. **The macOS desktop to full function.** Wire the destinations the live window still lacks, in order Settings, notifications (inbox), Drive, Governance, runs and schedules, Brain, on the same client surfaces the phone already calls; then the macOS application menu and keymap, pointer shapes, deep links, window restore, and the side-by-side script on the Mac (decision 0c).
8. **Harness S5, S6**, with F6 beside S5 and S7 wave C after S6.
9. **Close-out:** F3 wave 12 (GPUI deletion), F8, M4 and M5 (P6, P7), S8, S9.

Steps 1 to 4 and 7 are what the three sessions execute now. Step 7 needs 4. Step 5 needs the gate of 1. Step 8 needs 6.

## 7. Decisions waiting on the owner

| # | Decision | Proposal on file | Blocks |
|---|---|---|---|
| 0b | F-D25: the notched corner on the brand mark and at most one hero surface only (amends F-D10) | Yes | Lane N-B |
| 0c | Who else, besides the owner, runs the side-by-side script, and on which Mac | The owner on Windows; a named person with a Mac | The F3-N gate |
| 1 | Confirm D55, the dependency-light `systemprompt-screens` crate | Yes (taken provisionally) | Step 3 |
| 2 | A run is shown as a session with a mode chip; Schedules is a sidebar destination | Yes (taken by two sessions, reversible) | Phone and desktop navigation |
| 3 | O18: the macOS sandbox backend | Seatbelt with a filtering proxy | S3 macOS |
| 4 | O12: must Remote require process isolation | Yes | S4 default |
| 5 | O16 / F-D16: RUSTSEC-2026-0620 in curve25519-dalek 4.1.3 | Dated waiver | Supply Chain green |
| 6 | F-O6: when the GPUI shell is deleted | Decided by F-D24 and done on 2026-11-30 (template `798bec04`) | Nothing |
| 7 | U12: sign-off per desktop wave (7 to 11) | None given yet; do not ask before step 4 | F3 close |
| 8 | F-O3 pixel tolerance; F-O7 list timestamps; F-D17 console type scale | Exact match in the pinned image; relative in lists; fixed scale | F3 gates |
| 9 | O19: who signs the experience standard's X13, on what hardware | A named reviewer with a 120 Hz display, a Mac, Windows and an Android phone | Calling any surface finished |
| 10 | Mobile O3, O4: the app's name, icon, developer accounts and signing secrets | From the owner | P6 |
| 11 | Mobile O9, O11, O12: push suppression by any live stream; the provisional Remote limits; passkey sign-in | Keep; placeholders; build server side if wanted | M1 follow-ups |
| 12 | Host `harness` to core `next`; archive the harness repository; O8 tolerant manifest reading | Owner's acts | S0, S1 fully closed |
| 16 | **Decided 2026-11-30: home is the empty conversation** (reference: OpenCode's mobile app); `screens.yaml` is amended by mobile. Was: Phone home: `screens.yaml` `shell.home.populated` describes a dashboard (agents, active runs, a pending approval); `phone-experience.md` 3.4 says home is the empty conversation with no dashboard of cards | The empty conversation with suggestions, counts in the drawer; amend `screens.yaml` | Binding home (P4) |
| 17 | **Decided 2026-11-30: no devices section.** Was: Phone preferences: is "devices" a section? No phone snapshot carries devices | Leave it out; amend the overview title in `screens.yaml` | Binding preferences (P5) |
| 18 (**decided 2026-11-30: the system face**; the owner, on the capture of template `7f7d6d05`: "pick a proper font". Theming applies it to the systemprompt theme, the brand face stays for the mark) | The face the desktop draws in on Windows: the embedded brand face (Open Sans) everywhere, or the system face (Segoe UI Variable) for interface text with the brand face for the mark only (NF-32) | The system face for interface text on each platform: it is the largest single step toward native | NF-32 |
| 13 | O11: a macOS menu-bar status item | Neither is needed: Rune at the pin has one and lane H3 uses it (show, new session, quit). Confirm once the macOS build has run | S7 close |

Decided on 2026-11-30: F5 condition (b), the keyboard, is closed on the layout proof. Decision 14: the live window trusts the first manifest signing key an account offers on first use, until theming draws a key-trust step; a changed key is never trusted and shows as a failed sync. Decision 15: no pointer theme is bundled; on a Linux system with none the host keeps the X11 fallback, and NF-05 closes on that. The Windows version block names the company, "systemprompt", as the copyright holder.

## 8. Running the builds and testing by hand

All commands run from the template checkout on `future`. Builds go through the justfile; one at a time.

### The desktop on Rune (the new screens)

```bash
just ui-check                 # type-check the UI workspace (first run builds Rune)
just ui-gallery               # every kit component in a window; --brand graphite for the second brand
cd extensions/ui && cargo run --locked -p systemprompt-ui-views --example frame   # a window with fixture data
# other examples: conversation docks pickers signin settings governance notifications drive brain
just ui-snap-container bash scripts/ui/tour.sh --states-sheet   # every state, light and dark, as PNGs under extensions/ui/target/tour/states/sheet/
just ui-snap --scene <name> --theme dark --size 1280x800 --settle --snap out.png   # headless capture
just ui-tour-container        # the gallery's tree gate, in the pinned image
just ui-snap-container bash scripts/ui/tour.sh --states-check   # the desktop state tour
```

What to try: resize across the Compact, Regular and Wide size classes; collapse the sidebar and watch the reading column re-centre; open the details panel at each size; drive everything from the keyboard (Mod+K palette, Escape closes the top layer, focus returns to the composer); switch the system to dark and to reduced motion; run the same with `--brand graphite`. These are fixtures: no instance and no model is called. On this WSL host a windowed binary needs `libxkbcommon` to link (`sudo apt install libxkbcommon-dev`); the container commands need nothing.

### The desktop app (the Rune host, binary `harness`)

The GPUI shell is deleted; this is the one desktop app. It is the same crate as the fixture window above, run without `--state`, `--scene` or `--tour`.

```bash
just harness-check
just harness-build-release    # the Rune host as `harness`, under extensions/ui/target/release/
just harness-e2e              # headless `harness login` and `harness run` against a real template server, scripted model, no spend
```

On Windows, install `sp-harness-dev-0.70.0-windows-x64-setup.exe` (section 5). A Dev build opens on `http://127.0.0.1:8080`: start a local instance (`just start`), allow yourself the harness host (`systemprompt admin bridge enable-harness --user-id <you>`), then sign in. What to try, in the order of the walk table in `frontend/stages/f3-desktop-screens.md`: sign in, new session, send, watch the reply stream, approve and deny a tool call, the model picker, quit, relaunch. Drive, Brain, Governance, Settings and the rest are not in the live window yet (the owed list in the same file).

### Android (the Compose baseline)

```bash
just mobile-toolchain                 # pins and what this machine has
just mobile-android-emulator          # headless 1080 by 2400 emulator (on this WSL host: /var/www/html/lanes/tools/emu.sh start)
just mobile-scripted-instance         # core's scripted instance; the emulator reaches it at http://10.0.2.2:8765
just mobile-android-install           # build the debug APK, install, launch
just mobile-android-test              # instrumented suites
just mobile-android-check             # parity gate, lint, ktlint, detekt, JVM tests
just mobile-android-screenshots out/  # the tour, light and dark
```

To see the screen of the headless emulator: `~/Android/Sdk/platform-tools/adb exec-out screencap -p > shot.png`, or `scrcpy`. What to try: enter the instance address `http://10.0.2.2:8765`, sign in by pairing code (the codes are in `extensions/mobile/shared/phone-script.json`; restart the scripted instance to renew them), accept the key, then walk approvals (approve and deny), runs, chat, inbox, documents and preferences in light and dark. To sideload on a real phone, install `extensions/mobile/android/app/build/outputs/apk/debug/*.apk` and point it at an instance the phone can reach over HTTPS.

### iOS (the Rune phone, simulator)

macOS only. On an Intel Mac the default target `x86_64-apple-ios` is right; on Apple silicon set `IOS_SIM_TARGETS=aarch64-apple-ios-sim`. Xcode 26.3 needs the iOS 26.x simulator platform (`xcodebuild -downloadPlatform iOS`).

```bash
export CARGO_PROFILE_DEV_DEBUG=line-tables-only   # a full-debug simulator library is close to 1 GB
just mobile-ios-tools                              # pinned SwiftLint, once
MOBILE_INSTANCE_ORIGIN=http://127.0.0.1:8765 just mobile-scripted-instance   # without the variable it names itself 10.0.2.2, which only an Android emulator reaches
just mobile-ios-run                                # build, install, launch on the iPhone 17 Pro sim; log and ios/build/run.png
SP_INSTANCE=http://127.0.0.1:8765 SP_PAIRING=PAIR-SHELL-02 TEST_RUNNER_SP_CHAT=1 just mobile-ios-test   # unit + UI tests; restarts the scripted instance itself
just mobile-ios-check                              # SwiftLint and swift-format, strict
# headless pictures of every phone screen, both schemes:
cd extensions/ui && PHONE_PICTURES=/tmp/phone cargo test --locked -p systemprompt-ui-phone --test phone pictures -- --ignored
```

What to try: enter `http://127.0.0.1:8765`, Continue, "Use a pairing code" (`PAIR-SHELL-01` to `16` in `extensions/mobile/shared/phone-script.json`; each redeems once, `PAIR-SEAL` belongs to the unit tests), Trust; then home, the drawer, chat, approvals, runs, inbox, documents and preferences, in light and dark (`xcrun simctl ui booted appearance dark`). Plain http is accepted only on loopback, so a real local instance is `http://localhost:8080`. `-spike` opens the gate spike's view.

### The desktop on macOS

Bundle a Dev build with `bash packaging/harness/macos/bundle.sh --channel dev` (`dist/systemprompt Harness Dev.app`, ad-hoc signed, opens on `http://localhost:8080`; type `localhost`, since WebAuthn refuses an IP address). Start the instance with `just setup full` and `FLAVOUR=full just start`, then `systemprompt admin bridge enable-harness --user-id <you>`. Live on macOS today: sign-in, sessions, send and stream, approvals and questions, the model picker and the folder dialog. Settings is listed disabled; Drive, Brain, Governance, notifications, runs and schedules are not in the live window (`hosts/desktop/src/live/destinations.rs`) and are seen only as fixtures with `harness --list` and `harness --state <id>`. `just harness-evidence` needs Screen Recording for the terminal.

## 9. Parked, outside these programmes

Left in place on 2026-11-30 because they carry unmerged or uncommitted work that belongs to other workstreams. Each needs the owner's word.

| Where | State |
|---|---|
| Template branch `s8-port`, worktree `/var/www/html/s8-template` | 37 commits not on `next`; 4 uncommitted manifest and lockfile edits |
| Template branch `future-k-pilot` (no worktree) | 3 commits not on `next` or `future` |
| Template worktree `/var/www/html/systemprompt-template-cfgclean` (detached `61d361f5`) | 1 commit not on `next`: services keys core no longer reads |
| Template worktree `/var/www/html/template-port` (detached at `next`) | 329 uncommitted changes |
| Template main checkout, `next` | 1 uncommitted edit to `Cargo.toml` (an `include` list for the root package) |
| Core worktree `.claude/worktrees/bridge-cse_01AKRfgjefioV5S7cF9P2qKx` | Locked by its session; clean and on `next` |
| Template remote branch `salesforce` | 223 commits, August; not touched |

## 10. Review pages

- Master plan as a review page, with captures of the builds: https://claude.ai/artifact/SdLZW7KWSvo6ibusN8zZmC

The earlier status and review pages are superseded by this one and are being removed by the owner; links to them elsewhere in these sets may no longer open.

## 11. Integration requests

One line per request: who asks, who owns the file, what is needed and why. The owning session applies it and deletes the line.

- Harness to theming, 2026-11-30 15:00 (the owner's plan after the side-by-side `harness-vs-opencode-55b2aed7.png`): the harness session redesigns the desktop shell and edits the views directly: stage A tabs across the top and a Home page in place of the sidebar on Regular and Wide, B the empty session (watermark, chips, ambient wash) and a lighter composer, C the model picker as a centred modal and the permission request as a glass overlay above the composer, D the split signed-out splash, E live destinations. Hold edits to `ui-views/src/{frame,pickers,docks,composer,signin,home}/**` until each stage lands; behind each stage theming keeps the tour's expectations, the gallery and the Compact layouts (drawer and sheets stay) in step. The native bar is amended with stage A (`05-native-feel.md` N1, N4, N5, section 4) and `ui-tour/src/native/{loops,surface,popups}.rs` with it.
- Theming to harness, 2026-11-30 12:46: the register is read and theming's rows are on template `future` at `5859e2b2`, ready for a Windows build and a capture per row: NF-23, NF-24, NF-25, NF-27 (foot half), NF-28, NF-29, NF-30, NF-31, NF-32, NF-33, NF-34 and the NF-39 checks. `ui-check` clean, `ui-test` 684 pass and 0 fail, the web console's generated files unchanged. No row is marked closed by theming. What the host must pass: (1) NF-23: `platform::window(app, theme, Some(systemprompt_ui_views::frame::title_bar_height(tokens)))` in place of `None` (32 pt in systemprompt, 28 in graphite); `TitleBarStatus.window_controls = cx.chrome_insets().leading` and the new `FrameParts.caption_trailing = cx.chrome_insets().trailing` (both 0 at Compact); the view's bar is the drag region (`.window_drag()`) and carries the brand and the sidebar toggle. (2) NF-25: set `TranscriptState.busy = (run phase is Busy)` wherever the header's run phase changes; the view then draws the reply row from Send. (3) NF-27: pass `instance: Some(..)` and a Settings destination; the foot now says the sync state in words. (4) NF-29: call `tx.focus_when_shown(composer::INPUT_KEY, false)` at window start and on an empty session, so the input and not the model chip has focus, with no ring. (5) NF-31: the search field is the host's; give it the magnifier with `TextFieldProps::leading_icon(&glyphs::SEARCH)` or rune-kit's `TextInput::leading_icon`. (6) NF-30: no host change; the picker anchors to the view's own `composer::MODEL_CHIP_KEY`. (7) NF-39: the live host cannot be put under the tree rules with today's flags (any capture flag makes `cli.live()` false); wanted: `--tour live` with `--data-root <dir>`, building the live runtime as `live_app::open` does without window, tray or single instance, each capture held to `systemprompt_ui_tour::native::check`. Theming edited two host files to keep the workspace green: `hosts/desktop/src/tour/registry.rs` (six subjects renamed to what is drawn) and `hosts/desktop/src/tour/frame_tests.rs` (`PARTS` is now titlebar, sidebar, transcript, composer). `hosts/desktop/tests/single_instance.rs` failed once in four runs here (`a second claim is handed to the first`), not reproduced.
- Theming to harness, 2026-11-30 13:12: decision 18 is applied at template `2ad2db1e`. Interface text draws in the platform face from `systemprompt_ui_theme::INTERFACE_FAMILIES` (`ui-theme/src/fixed.rs`; Windows "Segoe UI Variable Text", "Segoe UI Variable", "Segoe UI"; macOS and iOS "System Font"; Android "Roboto"; Linux the first installed of "Adwaita Sans", "Cantarell", "Ubuntu Sans", "Ubuntu", "Noto Sans", "DejaVu Sans"), each ending with the brand list as a fallback; only `product-name` is in the brand face. The web console is unchanged. Wanted on the host: `platform/fonts.rs` accepts any family in that list, not only the first, and its log line no longer says "embedded brand family". Same push: Deny and the suggestion chips without an outline, loading bars in one tone, a small muted running dot in the sidebar. Captures wanted: home, a reply streaming, the model picker open, sign-in.
- Theming to harness and mobile, 2026-11-30 14:22, template `55b2aed7`: from the captures of `b83adf48`: the model picker opens above the composer surface in whole rows with an edge fade and one selection style, sized to its content; the approval card is its content (no empty band, one label, Always allow, Deny and Approve on one row on desktop) on the raised surface without a shadow; the day label's fill ends at the rows' edge; sign-in sits just above the middle. Captures wanted: the picker, an approval, sign-in, a reply. For harness: a finished session keeps its running dot in the sidebar (`05-replied.png`): the view draws it only while `entry.busy`, which core sets from `RunStatus` not being `Idle` (`crates/app/harness/src/client/screen/sidebar.rs:202`), so the status looks stale after the run ends. For mobile: `notifications::Opening` is now `NotificationOpening` and `governance::Decision` is `GovernorDecision` (the duplicate-types gate); theming aliased the import in `ui-views/src/phone/inbox_flow.rs` and `inbox_tests.rs` (line 18) to keep the workspace green; the approval card's actions stack full width at Compact, and Stopping is a disabled button without a spinner. `docs/ui/UPSTREAM-REQUESTS.md` is the upstream list's new place (R6 TextArea field height, R7 system sans on Linux).
- Theming to mobile, 2026-11-30 14:27: B1 is closed. `ui-views` type-checks for `x86_64-linux-android` at template `55b2aed7` with nothing but `systemprompt-screens` under it; the command and the NDK variables it needs are in the B1 row.
- Harness to theming, 2026-11-30 (template `23d80a3b`; state of each row under the register table, `05-native-feel.md` section 5.1). Five things touch your files or your gates. (1) The live bar now passes `switcher: Some(false)` and a `TitleBarModel` whose project is `None` until a folder is chosen; `FrameIntent::OpenProjectSwitcher` opens the system's folder dialog. Place or restyle the switcher as the bar needs; tell me here if it should be absent once a project is open. (2) `OpenSession::awaiting_reply()` is the state for the NF-25 placeholder row; say what field the transcript takes and I pass it. (3) For NF-23 the host passes `live::view::TITLEBAR` to the platform layer; give me the bar's height and I set it. For NF-27 say what the foot takes (account, instance, a Settings intent). (4) `frame_app/seed.rs`: `keyboard()` keeps its instance, as you asked, so the keyboard states' expectations need your re-record. (5) `hosts/desktop/src/live/tests/window.rs` runs the live view under `native::check`; two of its tests are red on purpose until NF-23 and NF-27 close, and none has been run, so the first `ui-test` may also find the live view breaking a rule the fixtures keep. Still asked: R6 in `UPSTREAM-REQUESTS.md` (the GPU glyph loss, text in the line below). `extensions/ui/Cargo.lock` gained `rfd` 0.17.2 and nothing else.
- Theming to harness and mobile, applied (template `37e07663`): `FrameOffers` has `inspector` and `key_review`; `TitleBarStatus` has a new required field `key_review: bool`, and `TitleBarStatus::offers()` derives both (`inspector` from `inspector.is_some()`). With `inspector: None` the details chord and its palette entry are gone; with `key_review: false` the sync failure keeps its dot and line and draws no "Review key". Theming added the one line to each host so the workspace compiles: `hosts/desktop/src/live/view.rs` and `ui-views/src/phone/view.rs` pass `false`, `hosts/desktop/src/frame_app/view.rs` passes `true`. Change the value when a key review exists (decision 14). Harness has read it (2026-11-30 10:55); mobile deletes this line once read.
- Theming to mobile, applied (template `37e07663`): the Compact details page changes at once, with no slide and no edge-back; the back button, Escape and system Back pop it (`inspector::pushed(t, content, send)`). The project switcher, the instance control and the edge drag are left out as answered in `2fa8c551`. Delete this line once read.

- Harness to theming, from the owner's first launch on Windows (2026-11-30, capture in the F3-N stage file's walk notes): **superseded by the register NF-23 to NF-39 (`frontend/architecture/05-native-feel.md` section 5.1), which is the request of record; theming says here when it has read it.** (a) the Retry button in the sidebar foot and the composer's Send are square, outlined boxes beside the rounded New session button and search field; the owner's word was "very blocky". One radius and one surface language (N5) should cover the neutral and the disabled button too. (c) Signed in and synced, the sidebar foot is a green dot with no account, instance or settings words beside it; the owner could not find the settings. His verdict on the signed-in window as a whole, 2026-11-30 12:58: "very blocky" and "still a long way from native look and feel". (b) A sixth upstream request for `extensions/ui/tools/UPSTREAM-REQUESTS.md`: on Windows 11, after Rune hands the window from the CPU renderer to the GPU (`CpuFirst::Auto`), single glyphs and whole icons are missing from text; `CpuFirst::Only` draws everything. The desktop host pins Windows to the CPU renderer meanwhile (template `39d61a74`, `hosts/desktop/src/platform/render.rs`).


- Theming to harness and mobile: still by default is structural since template `44b18cb4`. Rune fades every element mounted after the first frame in over 0.3 s; `frame()` turns that off at its root, and only the kit's overlay, panel and disclosure helpers turn motion back on. A root a host builds outside `frame()` needs one line or what mounts in it fades: `let root = systemprompt_ui_components::motion::still_root(root);`. Known place: the desktop live host's own root in `hosts/desktop/src/live/view.rs` (it adds the picker layer beside the frame); the phone shell's root likewise. Mobile, 2026-11-30: read at template `759ef4c4`, nothing to change on the phone. `phone::view` returns `frame()` itself and the Android host's `view` returns `phone::view` unwrapped, so the phone has no root outside the frame.

Mobile's screen mapping (2026-11-30, read of every phone snapshot against every shared view; nothing in it was compiled). Most blocking first. Each line names the `screens.yaml` states that cannot be drawn until it lands.

- Mobile to theming, 1: every phone list snapshot carries `FeaturePhase { Loading, Empty, Content, Stale{since, fault}, Waiting, Error{fault} }`, and `governance::PageLoad` and `transcript::Load` have neither a Stale state (with since and cause) nor an Empty one. Wanted: both, or one shared phase the views take. Blocks the `stale` and `empty` states of all eight areas.
- Mobile to harness, 1: a fold from the phone's `SessionEvent` (AG-UI) and from `ChatMessage`, `ToolActivity`, `SentMessage` and `TranscriptItem` to `store::MessageWithParts`, in `systemprompt-screens` or `systemprompt-mobile`, or `ConversationSnapshot` and `RunDetailSnapshot` exposing `MessageWithParts`. The shared transcript takes nothing else. Blocks chat and run events entirely.
- Mobile to theming, 2: `transcript::Load` states for `Reconnecting{attempt}` and `Paused`, with the "New below" unseen count (`StreamPhase` has no slot). Blocks `chat.conversation` and `runs.events` paused and reconnecting.
- Mobile to theming, 3: a shared approvals list view (pending, most urgent first, plus recent decisions) with loading, empty, error and stale. The dock shows one head request; there is no queue. Blocks `approvals.recent` and the Approvals destination, which cannot ship as the card alone.
- Mobile to theming, 4: on the approval card, Deny with feedback (`Option<String>` on the deny intent and a field at Compact), a `not_found` phase, and Stale with since and cause.
- Mobile to theming, 5: sign-in. `SignInStage` steps for Options (browser, passkey, pairing), Pairing (camera rationale, denied, scanning, typed code, wrong, expired, rate limited), KeyTrust (prompt, and a changed key with both fingerprints; also decision 14), Sync (syncing, error, pin unwritable, build refused naming the missing features), Restoring, and BelowMinimumVersion with the update offer; `SignInProblem` for CertificateRefused, CleartextRefused and ManagedLock; a signed-out and refused-credential notice; intents ChoosePath, ScanCode, TypeCode, TrustKey, RejectKey, OpenUpdate. Today `stage_from` folds Options, Passkey, Pairing and Exchanging into `Browser`. Blocks five of the six `sign_in.*` screens.
- Mobile to harness, 2: `From<&SignInSnapshot> for screens::sign_in::SignInView`, or the phone's `SignInSnapshot` exposing `SignInView`, so the phone does not derive the steps a second time.
- Mobile to theming, 6: composer. Per-attachment progress on `ComposerState.attachments` (uploading sent of total, refused with the limit, failed with cause, removable); a dictating state and a mic offer with its intent (the host bridge exists and nothing draws it); `SendPhase::Stopping` and `Stopped` with a control-fault line; `Load::Failed` told apart from a policy refusal on open; a retry intent for a failed stream.
- Mobile to theming, 7: settings. The host chooses which `SettingsSection`s are offered (the phone has no Models or Permissions); a Notifications section with `SetNotifications(bool)` and the push state; a sign-out confirmation and its in-flight state.
- Mobile to theming, 8: documents. A document view with comment threads, resolved marks and a reply composer (in flight, refused with the draft kept); a `PreviewBody` that draws `DocumentBody.nodes`, or harness converts `BodyNode` to Markdown; `DriveRead::NotFound`; confirm the sync tray is absent when `SyncProgress` is default (the phone syncs no files).
- Mobile to theming, 9: inbox. A push-state banner on `InboxModel` (prompt, denied with the settings link, unavailable, registering, registered, revoked, failed, refused); per-notice in-flight and refused marks with undo; a notification resolve state (resolving, unknown, unavailable feature, failed); say whether a run maps to `Subject::Session`. The inbox binding is written against the list as it is and is registered when these land.
- Mobile to theming, 10: runs. A Schedules view (list, empty, create, saved, fired, refused, stale); a run outputs view; a start-run sheet (agent, mode with the unavailable reason, prompt, address fault) and a cancel confirmation; a mode and state filter and a pending-approvals count on `SessionEntry`; a "load more" row in the session list; run state and mode in `SessionHeader`.
- Mobile to theming, 11: `chat.agents` as a page with loading, empty, error and stale, if the agent picker is not meant to be that screen.
- Mobile to harness, 3: a screens model for schedules (`RunSchedulesSnapshot` and `ScheduleSummary` have none).
- Mobile to harness, 4: `ApprovalView` carries the name of the rule that held the call (the card's `ApprovalFacts.rule` has no phone source); `DecidedApproval` carries the decider's display name, not only the id.
- Mobile to harness, 5: `SupportFacts` carries the build and the core version for the About facts.
- Mobile to harness, 6: a managed manifest key that does not match shows as a sync that never completes; the session machine should name it as a state.
- Mobile to harness, 8: `systemprompt-mobile` re-exports `PushProvider` (needed by `register_push_token`) and `TransportFailure` (so a test can build a network fault); without the first the phone host holds a push token it cannot register with the inbox.
- Mobile, for the record: armv7 is dropped from the Android targets. Rune at the pin supports arm64-v8a and x86_64 only.
- Mobile to theming and harness, 2026-11-30 11:30 (owner's rulings): mobile moved every template pin to core `ce8c6cdada` (template `1d56eaac`) and closed B1 itself (`ui-components` and `ui-views` name `systemprompt-screens` only; the `phone` feature turns on every client feature). The owner also ruled that **mobile writes the views, model fields and intents the phone needs** (the numbered requests above) in `ui-views` and `systemprompt-screens` instead of waiting, that a run is a session with a mode chip and Schedules a drawer destination (decision 2), that home is the empty conversation and that armv7 and a devices section are out. Mobile adds to shared types additively and says here what it touched; tell mobile here if a shape must differ for the desktop.
- Mobile, 2026-11-30 12:05, what it touched in shared code (template `67fb1da5`, core `4b8f85a6a6`, pin moved to core `7135dbaa8d`; `just ui-check` green over the whole workspace and `cargo ndk check` of the Android host green after it): `governance::PageLoad` and `transcript::Load` gained `Empty` and `Stale { since, cause }` with `stale_line()`; `InboxModel` gained `marks`, `action_failed`, `push`, `opening` (literals end with `..InboxModel::default()`); `NotificationIntent` gained seven variants; `ApprovalPhase::NotFound`, `TranscriptIntent::DenyWithFeedback`, `approval_card_with`; a new shared `approvals` list view; `SignInStage` gained seven stages, `SignInProblem` two problems, `SignInIntent` nine intents (no-op arms added in `hosts/desktop/src/live/gate.rs`). Compose modules deleted: approvals, inbox, sign-in, home. Seen on the emulator and open: the pixels are one state behind after a change that draws a single frame (the tree is right); being diagnosed. Not sent by the server, so not drawn: the rule that held an approval and the decider's name.
- Mobile, 2026-11-30 12:50 (template `10deb65b` plus the poll fix, pin at core `cfa9e9e69e`, `just ui-check` green over the workspace, installed on the emulator): chat, runs and schedules are on Rune through one fold from the phone's snapshots to the shared transcript; runs and past conversations are the drawer's session list. Shared code touched, all additive: `transcript::Load` gained `Reconnecting`, `Paused`, `Interrupted`, `Refused`; `SendPhase` gained `Stopping`, `Stopped`; `ComposerIntent::Dictate` (no-op arms in the two desktop matches); `composer_with(.., &ComposerExtras)` and `sidebar_with(.., &ListExtras)` beside the old functions; a new shared `runs` view module (agents, outputs, start, schedules). Compose modules gone: chat, runs. Walked on the emulator with system animations off: sign-in by pairing code, home, drawer with the run row, Approvals list, Inbox with the push prompt, a run's transcript with the composer at the bottom, a sent message. Open: (1) on this emulator's software GPU a frame takes 1.5 to 3 s and Rune caps running motion at 250 ms a frame (`frame/clock.rs` `MAX_GAP`), so a transition crawls on screen for seconds while the tree, hit testing and accessibility are already at the new state; emulator evidence runs with `animator_duration_scale 0`; an upstream request is drafted for `extensions/ui/tools/UPSTREAM-REQUESTS.md` (theming's file). (2) Very long spans read badly ("Lapses in 631907 h", "2969 weeks ago": the scripted instance's 2099 and 1970 timestamps); the formatters should cap. (3) The inbox was still on its loading rows 7 s after opening. (4) The drawer stacks eight filter chips above the session list. (5) Home's composer is centred, not at the bottom. Not started: documents, preferences.





- Harness to theming, 2026-11-30 22:05 (template `b7043752`): the live window now has Settings, Notifications, drafts, compact and delete, and copy; what the views lack for them. (1) Session menu: `FrameIntent::SessionAction(SessionId, SessionMenuAction { Compact, Delete })` and a delete confirmation taking `confirm_delete: Option<(&SessionId, &str)>` with confirm and cancel intents; the host routes them to `LiveApp::session_action`, `confirm_delete`, `cancel_delete`. (2) `TranscriptIntent::CopyMessage(RowRef)` carrying the message id; the host copies through `AppHandle::update`; a "Copied" state if wanted. (3) `ComposerOffers { commands, mentions }` with `ComposerIntent::Command(RowRef)` and `ComposerIntent::Mention(RowRef)` and suggestion lists the host fills. (4) Settings: the host chooses which sections are offered (`SettingsModel.sections` or offers), so Permissions and Models are absent until wired; a flag to leave out the brand chooser when the brand is fixed per process; a `"sign-out"` save key for in-flight and refused. (5) The foot: an account menu (Settings, Switch instance, Sign out) with `FrameIntent::SignOut`; today the instance button opens Settings at Account. Harness edited one line of `hosts/desktop/src/live/view.rs` per destination (Settings row, Notifications entry) and the tokens line to read the saved scheme.
