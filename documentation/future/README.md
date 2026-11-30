# The future programme: master plan

> **Not current functionality.** Everything under `documentation/future/` is work on the `future` branches of core and the template. Nothing here is shipped.

This page is the single entry for the three programmes on `future`: **harness** (the desktop agent and the retirement of the bridge), **mobile** (phone apps from the same extension) and **front end** (one theme source and one way of writing screens, called theming below). It says where each stands, what blocks it, what the owner must decide and what happens next. Detail lives in the three sets it links to; when this page and a stage file disagree, fix this page.

State as of 2026-11-30 10:30 UTC; the harness session's rows as of its milestone 1, 2026-11-30 10:10 UTC. Update this page in the commit that closes a stage or changes a blocker.

## 0. First priority: the desktop must feel native

On 2026-11-30 the owner ran the harness beside a native reference app (OpenCode's desktop app) and judged ours "a toy". Two separate causes:

- **The build that works is the old one.** The `harness` binary is the GPUI shell lifted from the harness repository: stock blue, a system fallback font, overlapping picker rows, a generic taskbar icon, a pointer that never changes. It is the only build wired to an instance.
- **The build that was designed is not wired, and was designed to the wrong bar.** The Rune screens run on fixtures only, and the UX bar asked them to animate every state change with flights, staggers and rolling figures, to box key hints inside controls and to decorate every surface.

The same two builds explain why "one harness has Drive and Governance and the other does not": the GPUI shell shows those destinations only when the instance admits the extensions (the local `full` flavour admits none, so they are hidden without a word), while the Rune example draws them from fixture data.

**Decision F-D23: native feel comes first, for desktop and phone.** The standard is [`frontend/architecture/05-native-feel.md`](frontend/architecture/05-native-feel.md): twelve rules (N1 to N12), the only motion allowed, 22 registered defects, and a side-by-side validation on native Windows and macOS builds signed by the owner. Stage **F3-N** ([`frontend/stages/f3-desktop-screens.md`](frontend/stages/f3-desktop-screens.md)) runs before the remaining desktop waves.

**Decision F-D24: one app, nothing interim.** Nothing has been released, so there is one desktop harness and one mobile app, both drawn by Rune. The GPUI shell is deleted inside F3-N and the Compose app module by module as its replacement lands; neither is patched, and no placeholder asset or half-wired destination is committed.

**Execution.** Three sessions run in parallel on `future`, each with a brief in the template checkout that fixes its lanes, its paths and its few validation milestones: `harness.md` (the one real native window, first run, the shell's deletion, core lane F3-C3, then S4), `theming.md` (the quiet kit, the views, the proof rewritten), `mobile.md` (the phone shell and host, the port, distribution, proof). Each keeps its own rows of this page current as it works.

## 1. Where the code is

| | Core | Template |
|---|---|---|
| Branch | `future` | `future` |
| Head | the commit that carries this page | the three sessions push through the day; the harness session's rows below were written at `f9aeb4b9` |
| Work on any other branch | none | none |
| Core pin | n/a | every workspace (root, tests, mobile, UI) and `bridge/CORE_REF`: `2769c63d00`, since template `b3529a40` (2026-11-30). `scripts/core-pin.sh --check-one` holds. The shell group is gone with the shell |

Every lane branch and lane worktree of the three programmes was merged and removed on 2026-11-30. Work starts from `future` and lands on `future`. The template pins one core rev everywhere, so the UI workspace builds against the screens crate. The GPUI shell is deleted (template `798bec04`): `extensions/harness` holds the brand crate alone, and the one desktop app is the Rune host, `extensions/ui/hosts/desktop`, binary `harness`.

Local checkouts: core `/var/www/html/core-future`, template `/var/www/html/template-future`. Evidence: `/var/www/html/lanes/evidence-{h,m,f}`. Lane briefs and reviews: `/var/www/html/lanes/tools`.

## 2. The three programmes at a glance

| Programme | Stages | Current stage | One-line state |
|---|---|---|---|
| Harness | S0 to S9 | **S3 and S4**, in part | The harness repository is lifted into core and the template and proven at parity (S0 to S2). Sandboxed mode works on Linux; Remote exists and is off by default. Composition, the bridge split, packaging and handover (S5 to S9) are not started |
| Mobile | M0 to M5 | **M3**, Android | The Compose Android app is complete as a baseline: all seven features, gated on the emulator. It is to be replaced by screens drawn by Rune (front end F5); none is ported. iOS has never run (needs a Mac). Distribution and proof (M4, M5) not started |
| Theming | F0 to F8 | **F3**, desktop screens | The theme source, the kit and the web console are in. Every desktop screen has a first Rune version that is **below the bar** (independent review: 5 to 7 of 10, bar is 8). The shipped desktop app is still the old GPUI shell |

How they depend on each other:

```
Harness  S0 ─ S1 ─ S2 ─ S3 ─ S4 ─ S5 ─ S6 ─ S8        S7 beside S3..S6, S9 after S5
                        │    │    │
                        │    │    └─ S5 manifest sync, S5-C2b ─► F6 runtime themes
                        │    └─ S4-C2 second-client scenario ─► phone chat (P4)
                        └─ execution modes ─► the phone is a Remote-only client
Theming  F0 ─ F1 ─ F2 ─ F3 ─ F8
                    └─ F5 Android on Rune ─ F6          F7 iOS is gated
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
| M0 Foundations | done for Android | iOS binding (XCFramework, Swift package) needs a Mac |
| M1 Core server | done, behind the Remote switch | Six medium review findings, owned by harness S4 |
| M2 Shared core | done for Android | iOS platform module has only compiled against a stub |
| **M3 Native apps** | **in part** | See the phases below |
| M4 Build and distribution | not started | Phase P6 |
| M5 Parity and proof | not started | Phase P7 |

M3 on Android is carried by front end F5 and runs as phases:

| Phase | State | Note |
|---|---|---|
| P0 Compose baseline | done | Seven features on `future`, now at core `e6f8b2f83b` |
| P1 Spike conditions | done | (a) and (c) closed by evidence; (b) closed by the owner on 2026-11-30: the layout proof is accepted, a real-phone check stays an F5 exit criterion |
| **P2 Phone shell** | **in progress** | Shell and host are written and on template `future` (`d4b977b4`, lane M-1; the Android build and release path in `51253182`, lane M-2), with no destination yet; not compiled: the manifests are owed (section 11) and it builds once B1 closes. Owner's decision of 2026-11-30: the `:app` module becomes the Rune host in lane M-1, so there is one APK and one application id from then on; the Compose shell goes in that commit and the Compose feature and design modules stay in the tree, frozen and out of the Gradle build, until the lane that replaces each deletes it |
| P3 Approvals and runs | not started | |
| P4 Chat, sign-in, home | not started | Needs harness S4-C2 |
| P5 Inbox, documents, preferences; Compose removed | not started | Live re-theme needs F6 |
| P6 Distribution (M4) | in part, not compiled | Lane M-2 on template `future` (`958a2bb5`): signed release build from an untracked keystore, a dry-run release job, the managed-configuration schema, a script that installs the release APK from the instance on a wiped emulator. First run at mobile milestone 3; names, icon and signing accounts are decision 10 |
| P7 Proof (M5) | in part, not run | Lane M-3: the 28 scenarios as data with one runner (core `634fdf3d28`); the parity gate and the device tour hold the Rune app (template `0aeae8b6`). First run at mobile milestone 2. Scenario 2 (passkey) cannot run: the instance has no ceremony |

### Theming ([set](frontend/README.md), [stages](frontend/stages/overview.md))

| Stage | State | What is left |
|---|---|---|
| F0, F1a, F1b Pin, theme source, `ui-theme` | done | Scene and stagger CSS variables once the template pins the core head |
| F2 Components and gallery | done | `Banner` and `Badge` can now be deleted (lane V1 landed) |
| **F3-N Native feel** | **in progress, first** | Opened 2026-11-30. Theming session: T1 (kit motion) is on `future` at template `50dd2c64`; T2 (chrome, surfaces, theme tokens), T3 and T4 (views) and T5 (proof) are being written; nothing is compiled until T1 to T4 are all in (milestone 1), so the UI workspace does not build between them. Lanes N-A, N-C, N-E and the side-by-side gate are the harness session's |
| F3 Desktop screens | in part, paused | Proof is red: 233 dated known failures, all ten motion-audit flows fail, tour expectations not re-recorded; 25 of 58 old tour rows ported; the review's gaps (governance line in the header, a real inspector, streaming design, Wide layout, large text); a second review; the owner's sign-off per wave (U12); then wave 12 deletes the GPUI shell |
| Web console | done | Six layout waivers on pages with no seed data |
| F5 Android on Rune | blocked | Blocker B1; then waves 13 to 15 (the mobile phases P2 to P5) |
| F6 Runtime themes and forks | not started | Needs F5 wave A and harness S5 |
| F7 iOS | gated | No text input or VoiceOver bridge at the Rune pin |
| F8 Close | not started | Needs F3, F5, F6 |

## 4. Blockers

| # | Blocker | Blocks | Unblocked by |
|---|---|---|---|
| B0 | **The desktop does not feel native, and no build is both real and good** (22 defects, `frontend/architecture/05-native-feel.md` section 5) | Every front-end and phone stage; any demo | Stage F3-N: one real Rune window, the quiet kit, the native host, the proof rewritten, a working first run; then the owner's side-by-side sign-off |
| B1 | `ui-views` depends on the engine, so it does not build for Android | P2 to P5, all of F5 | **Core half done and pinned**: lane F3-C3 is on core `future` (`82addc82c9`, table in `harness/f3-c3-moved-paths.md`), it compiles in the root build, and the template pins it (`b3529a40`). Left: `ui-views` onto `systemprompt-screens` only (theming lane T6), then the three old dependency lines leave its manifest |
| B2 | The unified template head is not green | Trust in every later gate | Section 5 lists each red check; step 1 of section 6 |
| B3 | Desktop screens are below the bar and unsigned | F3 close, GPUI deletion, F8 | The measured debt, a second review, then U12 |
| B4 | Remote is off by default with nine items owed | Any phone session against a real instance; S4 close | Harness S4 follow-up lanes |
| B5 | No Mac in the loop | iOS at all (M0 to M3 iOS halves, F7), macOS evidence (S2), macOS sandbox (S3) | A person with a Mac, or a hosted macOS evidence run |
| B6 | No real phone | F5 exit (TalkBack, keyboard), push delivery, every performance figure | A person with an Android device |
| B7 | Rune limits at the pin: no finger velocity on release, no drag-driven flight, no predictive back. (A menu-bar item is not one of them: read in source on 2026-11-30, Rune at `7b4354bb` has a status item on macOS, a StatusNotifierItem on Linux and `Shell_NotifyIcon` on Windows, and the host uses it; unproven until the first run) | Parts of the phone gesture design; O11 | Upstream requests, or a pin bump (`just ui-rune-bump`) |

## 5. Validation of the unified heads

One local pass on template `6e9c8e6a`, 2026-11-30. A red row is a next step, not a reason the work is off `future`.

| Check | Result | Note |
|---|---|---|
| `just preflight-static` | green | All 50 source gates. First run failed on one file over the 300-line ceiling (`frame/window.rs`, from lane V1); split in `6e9c8e6a` |
| `just mobile-android-check` | green | Parity gate, lint, ktlint, detekt, JVM tests. The failure that parked the re-pin was two over-long lines and three ktlint layout findings; fixed |
| `just ui-check` | theming crates green, 2026-11-30 10:13, template `08e972fa` (theming milestone 1, first command) | `ui-theme`, `ui-components`, `ui-gallery`, `ui-tour`, `ui-views` (library, tests, examples), `motion-audit` and `themegen` type-check with no warning after lanes T1 to T7. Still red in the workspace, in files of the other two sessions: seven errors in `hosts/desktop/src/live` and `frame_app/view.rs` against the views' new shapes, and five in `ui-views/src/phone` (compiled only with the Android host); both lists are in section 11 |
| `just harness-check` | green, 2026-11-30 10:08, template `f9aeb4b9` (harness milestone 1) | The brand crate and its tests; the shell is deleted |
| `just build` | green, 2026-11-30 10:08, template `b3529a40` plus the lanes pushed during the run (harness milestone 1) | Root workspace at core `2769c63d00`, 12 minutes: core lanes F3-C3 and H4 (discovery, the manifest refusal, `admin bridge enable-harness`) compile on the server side. The desktop host (`hosts/desktop`: live app, native host, headless mode, about 5,000 new lines) has **never been compiled**: `just ui-check` stops in the view crates before it (row above) |
| `just ui-tour --check` on the host | not run | The gallery binary does not link on this WSL host (no `libxkbcommon`); the tour runs in the pinned image (`just ui-tour-container`) |
| Desktop state sheet in the pinned image | rendered | 126 captures. This is a render, not the gate: `tour.sh --states-check` was not run and is expected red until the expectations are re-recorded |
| Tests (`harness-test`, `ui-test`, `mobile-android-test`, root tests) | not run | Type-checks and static gates only in this pass |
| Android emulator | not started | adb never attached to the emulator container; phone captures are from the 07:20 tour on the commit before the re-pin |

Hosted runs: template `20057c28` (the merge, before the fixes): Mobile failed (the ktlint findings above) and Harness failed; Gates, UI and Flavours were superseded. Runs on `6e9c8e6a` were queued when this was written. Core `b0ab6ebbb3`: Quality and Supply Chain failed (Supply Chain is the known advisory, decision 5; Quality unread); CI queued. Reading these is step 1.

## 6. Next steps, in order

1. **Stage F3-N, native feel, to its signed gate.** Five lanes: N-A one real Rune window on a live instance (frame, conversation, composer, picker); N-B the quiet kit (motion removed, icons with tooltips, one surface language, anchored popups); N-C the native host (icon, tray, pointer, embedded fonts, Wayland and software paths, Windows and macOS installers); N-D the proof rewritten to the native bar; N-E a first run that can sign in. The GPUI shell is deleted inside this stage. Step 5 is paused until it is signed; the phone port (step 7) runs beside it on the same kit.
2. **Make `future` green.** Re-record the desktop state tour (`bash scripts/ui/tour.sh --states-update`), read the diff, delete the `KNOWN.tsv` rows that now hold; fix whatever section 5 shows red; read the five template workflows and the four core workflows on the heads above.
3. **One core pin.** Move every template workspace to the core head with `just core-pin` and `scripts/core-pin.sh --ui`, so the UI workspace sees the screens crate.
4. **Unblock the phone (B1).** Core lane F3-C3; `ui-views` onto `systemprompt-screens` only; the Android host back onto `ui-views`; then open P2.
5. **Desktop to the bar (B3), re-read against the native bar.** The ten motion-audit flows; the known failures; the review's five headline gaps; a second independent review; then ask for U12.
6. **Harness S4, then S3.** The nine items before Remote is on; S4-B3 and S4-C1 to C4; the S3 conformance and scenario lanes; the macOS backend once O18 is confirmed.
7. **Phone port, P3 to P5**, to the native bar's section 7, each closing with the Compose module deleted.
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
| 14 | The first manifest signing key the active account offers is trusted on first use by the live window (a changed key is never trusted and shows as a sync failure). The old shell asked on a key-trust screen; no Rune view for it exists yet | Keep trust on first use until theming draws the key-trust step, then ask | The F3-N gate (sign-in) |
| 15 | A bundled pointer theme for systems with none (NF-05). No licensed cursor art is in the repository; today the host falls back to X11's built-in cursors and logs the fix | Ship Adwaita's cursors (CC BY-SA 3.0 / LGPL 3) under `hosts/desktop/assets`, or accept the X11 fallback | NF-05 fully closed |
| 13 | O11: a macOS menu-bar status item | Neither is needed: Rune at the pin has one and lane H3 uses it (show, new session, quit). Confirm once the macOS build has run | S7 close |

Decided on 2026-11-30: F5 condition (b), the keyboard, is closed on the layout proof.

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

### The desktop that ships today (the GPUI shell)

```bash
just harness-check
just harness-test
just harness-build-release    # extensions/harness/target/release/harness
just harness-e2e              # headless harness against a real template server, scripted model, no spend
```

Run `extensions/harness/target/release/harness` for the window. Sign in against a local template server (`just start`) or the scripted instance. What to try: first run to first answer; approve, deny and retry a tool call; go offline and back; Governance, Drive, Brain and Settings.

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

Rune on the phone is not runnable as an app yet (blocker B1); its compact rendering is seen through the desktop examples at a phone size.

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

- Harness to theming, for the next pin move (not pinned yet; the harness session moves the pin once its host takes them and says so here): core `3b7168f902` adds `SyncFailure::HarnessHostWithheld` and `SyncFailure::HarnessNotEnabledForUser` (`fix()` gives `Fix::AskAdministrator` for both), so the exhaustive matches in `ui-views/src/governance/strings.rs` `failure()` and `ui-views/src/frame/strings.rs` `cause()` need the two arms and their one line each. A wildcard arm there today would let the pin move without breaking the crate.
- Theming to mobile: `ui-views/src/phone/view.rs:37` builds a `TitleBarStatus`, which has new fields (template `docs/ui/live-host-parameters.md`), and `ui-views/src/phone/destinations.rs` lines 19 and 49 to 57 use `governance::Admission`, which lane T6 deleted: use `systemprompt_screens::destinations::{DestinationAdmission, NotAdmittedReason}` with `frame::admission_reason`, and `frame::availability_reason(Availability::Detached)` when signed out. `pub mod phone;` is in `lib.rs` behind the `phone` feature (template `7addfc33`). These five errors are all that stops `ui-views` type-checking with the `phone` feature (theming `ui-check`, 2026-11-30 10:10): `phone/view.rs:38` `TitleBarStatus` needs `palette`, `status_open` and `switcher` and `sync: Some(session.sync)`; `phone/view.rs:62` `SidebarParts` needs `failed`; `phone/mod.rs:93` needs an arm for `FrameIntent::RetrySessions`; `phone/destinations.rs:19` imports the deleted `Admission`. Because the Android host turns the feature on for the whole workspace, a plain `just ui-check` is red for every session until they are in; theming checks with `--exclude systemprompt-ui-android` meanwhile.
- Theming to harness (lane T5, template `b0e8d98c`): (a) `extensions/ui/budgets.json`: remove the retired flows `frame-session-select` and `talk-first-send` (the budgets gate accepts dropping a flow the audit no longer names). (b) `extensions/ui/hosts/desktop/src/tour/registry_flow.rs`: delete the `first-send` and `inspector-return` states, their scripts `FIRST_SEND` and `INSPECTOR_RETURN` in `conversation.rs`, and the checks of them in `talk_tests.rs` and `frame_tests.rs` (the "shared title" flight); until then the tour reports missing expectations. (c) Every picker and menu opener the host builds sets `.expanded(true)` while open: the tour's N8 rule reads anchoring from it.
- Theming to mobile: the Compact details page in `ui-views/src/frame/inspector.rs` (`pushed()`) is a fixed 150 ms slide on `panel` with a release-triggered edge-back at a third of the width. It does not track the finger, so it is not the platform's navigation motion (native bar section 7). Rune at the pin has no predictive back (B7): say whether the phone host supplies the navigation and the view should drop its own slide. Mobile, 2026-11-30: the phone host supplies no navigation motion at the pin (B7), so pushed pages in the phone shell change instantly and system Back pops them; the view should drop its slide and its edge-back, which on Android is the system's back gesture.
- Theming to harness (applies the leave-out request, template `2fa8c551` and `3562f41c`): every title-bar control is an `Option` on `TitleBarStatus` (`instance`, `sync`, `switcher`, `palette`, `inspector`; `None` leaves it out), `ComposerHost.offers: ComposerOffers { attach, edit_last }`, suggestions left out by passing none; `SidebarParts.failed: Option<&str>` is the failed session list with `FrameIntent::RetrySessions`; `SignInProblem::Insecure`, `NoHarnessHost` and `NotEnabled` exist. The host files that must take the new shapes before the UI workspace type-checks: `hosts/desktop/src/live/{view,intents}.rs` and `frame_app/{view,session,mod}.rs` (new `TitleBarStatus` fields, `failed`, `offers` on `C_HOST` and `FrameParts`, `frame_key` and `palette_entries` with offers, `RetrySessions`, `ComposerState.picking_model`, `titlebar` with its `header` argument, `with_composer` without `t`, `Destination.unavailable`). Exact signatures: template `docs/ui/live-host-parameters.md`. Theming `ui-check` at 2026-11-30 10:11 (template `d82cebf1`, without the Android host) reaches the desktop host and stops on these twelve, all the new shapes: `frame_app/view.rs:148` `EmptyState::description` (an empty state is `EmptyState::new(key, line).build(t)`); `live/intents.rs:202` `ComposerHost` needs `offers`; `live/intents.rs:62` needs an arm for `FrameIntent::RetrySessions`; `live/launch.rs:95` a type mismatch; `live/view.rs:96` `with_composer` takes two arguments; `live/view.rs:120,122` `TitleBarStatus` needs `palette`, `status_open`, `switcher` and `sync: Some(..)`; `live/view.rs:139` `SidebarParts` needs `failed`; `live/view.rs:150` `titlebar` takes six arguments (the header); `live/view.rs:159` `HeaderParts` has no `model`; `live/view.rs:161` `FrameParts` has no `header`; `live/view.rs:174` `SignInModel` has no `reduced_motion`.
- Harness to theming, **blocking the desktop host's first compile**: the template pins core `2769c63d` in every workspace since `b3529a40` (harness milestone 1, 2026-11-30), so the UI workspace now sees the screens crate. `just ui-check` on that commit stops in theming's crates with nine errors, and the host (`hosts/desktop`, the live app and the native host, never compiled yet) is not reached until they are gone: `ui-views/src/frame/strings.rs` lines 122, 129, 147, 157 and `governance/strings.rs` line 82 mix `SyncErrorKind` with `screens::governance::SyncFailure`; `transcript/body.rs` lines 49 and 50 pass `TodoStatus` where `TodoProgress` is expected; `signin/model.rs` line 118 lacks the arms for `SignInFault::HarnessHostWithheld` and `HarnessNotEnabledForUser`; `ui-gallery/src/app.rs` line 25 calls `EmptyState::description`, which the kit no longer has. Core's side of F3-C3 compiles. Delete this line when `just ui-check` reaches the host.
- Theming to harness: lane T6 is in (template `7addfc33`): nothing under `ui-views` outside `src/phone` names the engine, the harness client or the device crate, with ONE exception that keeps blocker B1 open: `ui-views/src/transcript/rows.rs` calls `summarize`, `metadata_text`, `output`, `exit_code` and `todos` from `systemprompt_harness::client::screen::transcript` (core `crates/app/harness/src/client/screen/transcript/tool.rs`). They read a plain `ToolState` and return screens types, and were not in the F3-C3 move. Please move the five to `systemprompt_screens::transcript` (re-exported at the old path) and re-pin; theming then changes that one import and `systemprompt-harness` leaves `ui-views/Cargo.toml`. `systemprompt-engine` and `systemprompt-device` can leave it now; no test or example needs them. Host changes that go with it: `signin::stage_from(&SignInView, online)` takes `state.view()`; `frame::admission_reason` takes a `DestinationAdmission` (pass `model.admission(ExtensionDestination::X)`); `GovernanceDetail.admission` and `DrivePage.admission` are `DestinationAdmission`; `governance::Admission` is gone; a vault fault is `SignInProblem::Insecure`.
- Harness to mobile: the UI workspace's `[profile.release]` is the desktop app's (`opt-level = 3`, thin LTO, `codegen-units = 4`, `strip = "debuginfo"`), since `harness` ships from it. The phone's small build is a profile of its own, `[profile.phone]` (inherits release, `opt-level = "z"`, `codegen-units = 1`, never `strip = true`): `extensions/mobile/shared/build-android.sh` builds the Android host with `--profile phone` and reads `target/<triple>/phone/`.
- Mobile to theming, answered in part (template `2fa8c551`): the project switcher and the account or instance control are left out by passing `TitleBarStatus { switcher: None, instance: None, .. }`; the left-edge drag is off with `FrameParts.drawer_edge_drag = false`; the drawer and the Compact details page move on the one `panel` curve (150 ms, no bounce, instant under reduced motion), not a spring. Still open, and the same question as the pushed details page above: whether the phone host supplies the system's navigation motion so the view drops its own.
- Mobile to theming: themegen's `extensions/ui/generated/android/values{,-night}/colors.xml` carry no `tools:ignore="UnusedResources"`, unlike every other generated file. `:app` now reads that directory in place and uses only `theme_brand` and `theme_on_brand`, so its lint (warnings are errors) will fail on the rest until themegen emits the attribute there too.
