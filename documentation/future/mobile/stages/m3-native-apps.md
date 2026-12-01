# M3. Native apps

**Goal.** A SwiftUI app and a Jetpack Compose app that are drawn from the shared client state machines, with every feature an opt-in module and navigation built from the admitted features.

**Entry.** M2 closed.

**Amended 2026-11-29.** On Android this stage is superseded by front-end F5 ([`../../frontend/stages/f5-android.md`](../../frontend/stages/f5-android.md)): the Android lanes below draw with Rune in `extensions/ui` and no longer write Compose screens. The iOS lanes wait on front-end F7's gate. M3-C5's theme generation is front-end F1a's `themegen`.

**Specification.** `../architecture/05-native-apps.md`, `../architecture/04-shared-core-and-bindings.md` section 7.

**Rule for this stage.** Every feature is two lanes, one per platform, opened together from one brief. The brief names the feature's state machine, the domain states it reports (loading, empty, content, error, stale, waiting), its actions, and the screens to draw. Both lanes draw from the same state and forward the same actions; neither holds domain state of its own, and each shapes its own screens. The two lanes own disjoint trees (`extensions/mobile/ios/**` and `extensions/mobile/android/**`) and never wait on each other.

## Wave A — app shells, two lanes, parallel

| Lane | Platform | Owned paths | Work |
|---|---|---|---|
| **M3-A1** | iOS | `ios/App/**`, `ios/Design/**`, `ios/Features/SignIn/**` | Entry point; navigation built from the list of admitted features; the single place model callbacks hop to the UI thread; design components over generated colours and type; sign-in (instance entry, browser sheet, passkey, pairing-code scanner, key-trust prompt, sync state); a home screen assembled from whichever features are present; the localisation catalogue |
| **M3-A2** | Android | `android/app/**`, `android/design/**`, `android/feature/signin/**` | The same |

Serial before the rest: every later lane builds on the shell and the design components.

**Wave gate (L1).** Both apps compile for the simulator and the emulator with no optional feature included.

## Wave B — three features, six lanes

| Feature | iOS lane | Android lane | State machine |
|---|---|---|---|
| Runs | **M3-B1** `ios/Features/Runs/**` | **M3-B2** `android/feature/runs/**` | Session stream; lists; schedules |
| Approvals | **M3-B3** `ios/Features/Approvals/**` | **M3-B4** `android/feature/approvals/**` | Approval queue; notification actions |
| Chat | **M3-B5** `ios/Features/Chat/**` | **M3-B6** `android/feature/chat/**` | Session stream; the composer with on-device dictation, camera, photo and file attachments, and the share-into-app entry point |

Six lanes exceed the cap of four: open Runs and Approvals first, Chat as lanes free up.

## Wave C — two features and assets, five lanes

| Feature | iOS lane | Android lane | State machine |
|---|---|---|---|
| Inbox | **M3-C1** `ios/Features/Inbox/**` | **M3-C2** `android/feature/inbox/**` | Inbox; push registration; opening from a notification |
| Documents and preferences | **M3-C3** `ios/Features/{Documents,Preferences}/**` | **M3-C4** `android/feature/{documents,preferences}/**` | Documents; preferences |

| Lane | Owned paths | Work |
|---|---|---|
| **M3-C5 Brand, theme and feature selection** | `extensions/mobile/shared/{assets,features}/**` | From `BrandDecl` and `ThemeDecl`: the iOS asset catalogue and colour set, the Android resources, icons, the bundle identifier and package name; contrast checked at generation. From the composition's named slices: which feature targets the iOS project and which feature modules the Android project include |

**Wave gate (L1).** Both apps compile with every feature included and with only one; formatters and linters clean.

## Stage gate (L2)

Hosted runners, unsigned builds:

- iOS on macOS and Android on Linux: build; unit tests; lint and structure rules.
- The drift gate.
- Each app's navigation table matches the shared screen-and-state list for the features included.
- Three compositions build on each platform: every feature; runs and approvals only; chat only. A feature left out is absent from the binary.

Behavioural proof is M5's; this gate proves the apps build, are structured as specified, are the same shape, and honour opt-in.

## Exit criteria

1. Stage gate green.
2. Every feature in `05-native-apps.md` section 2 exists on both platforms and is reachable when included.
3. No networking, token handling, stream-cursor logic or domain state lives in Swift or Kotlin.
4. There is no administration screen.

## Decisions reserved to people

- The reference app's icon and name, and which features the reference composition includes.

## Android on Rune: lane states, 2026-11-30 10:40 UTC

The waves above describe the Compose and SwiftUI plan. On Android the stage is carried by the lanes of the template's `mobile.md`; none has been compiled, by design, until its milestone.

| Lane | State | Where |
|---|---|---|
| M-1 Phone shell and host | written in four passes, not compiled | template `d4b977b4`, `f35471a8`, `7ff9b006`, `0ddf3c99` |
| M-2 Distribution | written in three passes, not compiled | template `51253182`, `958a2bb5`, `8aef1182` |
| M-3 Proof | written, not run | core `634fdf3d28`, `4e93908798`; template `0aeae8b6` |
| M-4 Emulator and client | emulator proven live twice; Rust not compiled | template `e3185eda`; core `139fefcc0d` |
| M-5 to M-8 The port | seven of nine areas on Rune, compiled, installed and walked on the emulator (2026-11-30 12:50) | Sign-in gate, home, approvals, inbox, chat, runs, schedules: template `67fb1da5`, `10deb65b`; pin at core `cfa9e9e69e`. Compose modules deleted for each. Left: documents, preferences, the defects in the master plan's step 7, and every test, lint and scenario run |
| Run 2, lanes A-1 to A-4 (2026-12-01) | written, not compiled | Replaces M-5 to M-8 (F-D27). Template `5e9bc5e5` (Compose deleted), `a7a06826` (registry, parity, tour), `07c95504` (Schedules, the start form, the host bridge, sign-in stages, the push prompt, documents and history in `ui-phone`) |
| Run 2, lanes B-1 to B-9 (2026-12-01) | written, not compiled | Template `1c792b90` (the Android host mounts `ui-phone`, the feeds deleted), `113765ca` and `dd8b406e` (the registered defects), `29d5b575` (comments), `61aa4f69` and `fddf0890` (one sign-in machine, one client per process, the Custom Tab), `36a06052` (system bars, the release install). Lane B-9, the Kotlin half of the one sign-in machine, is template `8a9612a0` |
| Run 2, lanes B-10 and B-11 (2026-12-01) | compiled and tested on the Linux host: `ui-phone` 108 of 109 | Template `d4f1fc3e`. B-10: seven fixes read off the headless pictures (cadence in words, state in a row's text, start run and new schedule as pushed pages, a run row never cut, quiet Cancel run and Sign out that ask once, Resolve as an aligned action). B-11: the two tests B-10's first compile failed (the accent's contrast in light, Back dismissing the sign-out question). The one red left is the kit's notice button (R9) |
| Run 2, lanes C-1 to C-3 (2026-12-01) | written and pushed, nothing compiled | C-1 follows core's fields of `e1f6bb82f0` (template `161a7c13`); C-2 read the Android host, the binding crate and Kotlin against core at the pin and Rune at `d0f056a1` and found nothing that would not compile (no change); C-3 fixed four tour and script defects that would have failed a first run (template `f2841cbc`). Detail in the master plan's section 11 |
| Run 2, lane B-4 | waits on R5 | `ui-views/src/phone` is deleted in the push that carries theming's one line; `rustfmt` fails on the `mod` line if the tree goes first |

Milestone 1 (first compile, the empty shell on the emulator) passed on 2026-11-30 11:26 UTC. Milestone 2 as the brief defines it has not been run: the areas were type-checked and installed as they landed, with `just ui-check` green over the workspace.

Run 2 (2026-12-01) has two milestones in place of the brief's 2 and 3. **A**: the first compile of the host on `ui-phone`, `just ui-check`, `just mobile-android-check`, the scenario run, install and the emulator walk of every destination. **B**: the old shell gone, `just preflight-static`, the release build and the release install on a wiped emulator, the tour. **State 2026-12-01 08:35 UTC:** R1 is applied and part 1 of A is run (`ui-phone` compiles; tests 108 of 109). The owner asked for no expensive validation, so the rest of A and all of B are one pass, run once on the owner's word and stopped at the first red: `cargo test -p systemprompt-ui-phone`, `cargo ndk check` of the host, `just mobile-scenarios` with `SQLX_OFFLINE=true`, `just mobile-android-check`, install and the emulator walk, the release install and the tour.
