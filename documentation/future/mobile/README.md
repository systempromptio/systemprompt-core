# Mobile: iOS and Android apps from the extension

> **Not current functionality.** Everything under `documentation/future/` describes
> work that is designed and, in part, built on the `future` branch. Nothing here is
> shipped. The Status table below states what has been built and run. For what the
> platform does today, see
> [`documentation/`](../../README.md).

This directory is the specification and the staged implementation sequence for
phone apps built from the same extension as the desktop harness
([`../harness/`](../harness/README.md)). It follows the same conventions: stages
split into waves of parallel lanes with owned paths, and costly validation once
per stage.

## The intended state

1. **The phone is a client of the instance.** It chats with the instance's agents, starts and watches sessions and runs, approves or denies their tool requests, reads documents and receives notifications. Sessions it starts run in the instance's sandbox (the `Remote` execution mode). Because the instance records every session in every mode, the phone also sees those running on the user's desktop. It runs nothing locally.
2. **One shared Rust core, two native apps.** Sign-in, sync, typed calls, event streams and a state machine per feature are Rust, written once in core and shared with the desktop harness. Rune draws the screens on both phones from one Rust crate (`crates/ui-phone`, decision F-D27); Swift and Kotlin are thin platform shells. *(Was: SwiftUI on iOS and Jetpack Compose on Android, reversed on 2026-11-29 for Android and on 2026-11-30 for iOS.)*
   Every feature (chat, runs, approvals, inbox, documents, preferences) is an opt-in slice. There is no administration on the phone.
3. **Built in the extension.** `extensions/mobile/` in the template holds the iOS and Android projects; installs fork it beside their web, MCP and desktop extensions, and ship their own branded apps.
4. **Distribution without public listings.** Android: the instance serves a signed APK. iOS: private distribution to named organisations and a beta channel. Apple offers no route that avoids its sign-off.
5. **Each instance sends its own push notifications**, with its own credentials for its own app.

## Layout

| Path | Purpose |
|---|---|
| [`stages/overview.md`](stages/overview.md) | **Start here to do work.** Stages M0 to M5, dependencies on the harness stages, what runs in parallel |
| `stages/m0-…` to `stages/m5-…` | One file per stage: waves, lanes, owned paths, gates, exit criteria |
| [`architecture/`](architecture/) | The specification the stages implement |
| [`testing/`](testing/) | Deterministic strategy, scenarios and UI tests, evidence |
| [`phone-experience.md`](phone-experience.md) | The phone drawn by Rune: what each screen does with states, transitions, gestures and layout, how it is judged (the experience standard applied to the phone), and the plan to completion |
| [`risks-and-decisions.md`](risks-and-decisions.md) | Risks with mitigations; decisions taken and open; what was verified at source |
| [`../experience-standard.md`](../experience-standard.md) | The shared experience standard (rules E1 to E10, criteria X1 to X19), proposed by the harness integrator on 2026-11-29 for adoption by this set |

The operating model (lanes, hand-off notes, the three validation levels, decisions reserved to people) is the harness's: [`../harness/stages/operating-model.md`](../harness/stages/operating-model.md).

### Architecture reference

| File | Answers |
|---|---|
| `01-current-state.md` | What core already offers a phone, and what is missing |
| `02-target-architecture.md` | What the phone is; the layers; languages per repository; how phone, desktop, web and server link |
| `03-core-changes.md` | Every change to core, by crate |
| `04-shared-core-and-bindings.md` | The Rust core on a phone and how Swift and Kotlin call it |
| `05-native-apps.md` | `extensions/mobile/`: layout, screens, brand and theme, what a fork owns |
| `06-build-and-distribution.md` | Toolchains, the build graph, signing, installing with and without stores |
| `07-push-and-approvals.md` | The push channel and the approval step |
| `08-quality-and-gates.md` | Standards and gates for three languages |

## Decisions

| # | Decision |
|---|---|
| M1 | Scope: a client of the instance; `Remote` mode only |
| M2 | Shared Rust core with SwiftUI and Jetpack Compose. **Reversed for Android on 2026-11-29:** Android screens are drawn by Rune from the shared `ui-views` crate and Kotlin is a thin host; iOS is a gated stage (front-end F-D4, F-D5, [`../frontend/`](../frontend/README.md)). **Reversed for iOS on 2026-11-30:** the gate is met on the simulator and the iOS app is the Rune phone in a UIKit shell (template `0a5c04a8`); both phones converge on `crates/ui-phone` (F-D27) |
| M3 | iOS through Apple Business Manager custom apps and TestFlight; Android as a self-hosted APK |
| M4 | Each instance sends its own push notifications |

Further decisions and their alternatives are in [`risks-and-decisions.md`](risks-and-decisions.md).

## Status

State after the integration of 2026-11-30 09:00 UTC is on the [master plan](../README.md). No lane is open and no work is off `future`. From 2026-11-30 the phone is held to the native bar ([`../frontend/architecture/05-native-feel.md`](../frontend/architecture/05-native-feel.md) section 7), there is one mobile app and it is the Rune one (Compose gets no further work and is deleted as it is replaced), and the port runs in parallel with the desktop stage F3-N. By the owner's decision of the same day the `:app` module becomes the Rune host in lane M-1 of the mobile session (one APK, one application id); Compose feature and design modules stay in the tree, out of the build, until the lane that replaces each deletes it.

| Stage | State |
|---|---|
| M0 Foundations | Done. The iOS binding landed on 2026-11-30 (template `e79f479a`, reworked in `0a5c04a8`): the Swift is generated from the host's own static library with the binding crate's `uniffi-bindgen`, so there is one copy of `systemprompt-mobile` and no XCFramework. Earlier: the `systemprompt-mobile` crate, the phone closure gate, phone-target CI jobs and the first UniFFI surface are on `future` |
| M1 Core server | Lanes A1 (contract types), B1 (APNs and FCM channels, `push.yaml`), B2 (migration 035, push tokens, device routes) and B4 (association files, discovery `clients`, the Android package in the release proxy) are on `future` at `c1d24b20a`. B3 (sessions and approvals from a phone) waits on harness S4, and review C2 waits with it. Reviews C1 and C3 found no high finding; what they changed and what they left open is in `risks-and-decisions.md` section 4. The item C1 left open is closed: a provider verdict now revokes the token by its value, so a token the device registered in the meantime is kept. The release routes an anonymous caller reaches carry their own request budget, and the 404 such a caller reads is one fixed message. All of it was exercised on a running instance on 2026-11-27 |
| M1 Core server, later lanes | B3 (sessions and approvals from a phone: remote start, modes, filters, the approvals list) is on `future` at `c6b8ab4f72` behind the Remote switch, which is off by default. Review C2 failed its first pass together with harness reviews S4-D1 and S4-D2 (5 blockers, 10 findings in all); all ten are fixed in `lane/s4-d1f` and on `future` at `e8df358a0e`. An independent re-review on 2026-11-29 rated nothing high and six medium (`risks-and-decisions.md` section 5, D5); a follow-up lane owes those |
| M2 Shared core | Done for Android, on `future` at `c6b8ab4f72`: typed client calls, the Android platform module, the client state machines for sign-in, session, home and the six features, and the UniFFI surface over them. Independently reviewed; 3 blockers and 7 findings closed. Tests: mobile 48 and 19, client state 40, client phone 23, scripted instance 33; the three Android ABIs check and lint clean. In the template: the binding library, its AAR and the drift gate. **iOS, 2026-11-30:** the iOS platform module runs on the simulator: Keychain, discovery and pairing restore pass in `BindingSmokeTests` (8 tests) |
| M3 Native apps | Android only. Done and pushed (template `future` at `934169bf`): modules, navigation built from the admitted features, the whole of sign-in (browser, pairing with camera scan, key trust, sync, managed device) and home; 29 instrumented and 24 JVM tests; 29 states captured in light and dark from a 1080 by 2400 emulator. Built and merged on the template's integration branch, not yet pushed: approvals (37 JVM tests, 10 of 10 instrumented, 38 captures), runs (10 JVM, 5 of 5 instrumented, 54 captures; the reconnecting state is not reached) and chat (17 JVM, 7 of 7 instrumented, 40 captures; no stop and no approval link, because the client surface has neither). The four suites have not yet passed together on the merged tree: the first merged emulator run failed 30 of 47 on a lost route to the host and stale native libraries, not on the features. The gaps these three features found in the client surface are in `risks-and-decisions.md` section 5 (D7 to D9), with lanes `lane/m-ap1` and `lane/m-ch1` in progress. Not started: inbox, documents, preferences, the parity gate against `shared/screens.yaml`. Passkey sign-in is absent because the instance has no ceremony for it. *iOS: see the row "M3 on iOS" below* |
| M3 Native apps, since 2026-11-29 20:00 | **On Android this stage is now carried by front-end F5, on the owner's go of 2026-11-29: Rune draws the phone, staged.** The Compose app is the working baseline and proof harness, gets no further design polish, and is replaced feature by feature (approvals first); a Compose module is deleted only after its Rune replacement passes the same gates. Pushed: core `future` carries the client fixes of `d396c5fa53` (section 5, D7 to D9, closed); template `future` carries approvals, runs and chat on the old surface at `103cd8d7` (emulator 40, 10, 5 and 7; 67 JVM; 188 captures). Local on the template's integration branch, not pushed: the app on the new client surface (42 default, approvals 12, chat 11, runs 5; 77 JVM; 238 captures, gated once before the re-pin), the re-pin of all five workspaces to `ddb65cb0bf`, and the parity gate against `shared/screens.yaml` (14 self-tests, source mode green, exemptions down to 4 unbuilt screens and 2 unreachable states); that combined tree is half gated. Inbox, documents and preferences are written in Compose and not yet compiled; they are finished only to compiling and passing their flow tests, because their phone scripts and flow assertions carry over to the Rune port. The Rune entry spike passed with three caveats that close before any screen is ported: the accessibility tree is empty until the first input, the on-screen keyboard was never seen, and a debug build crashes in the emulator's Vulkan driver; if one cannot be closed, F5 stops and Compose stays. Lists show relative time; the detail screen and the accessibility label show absolute time; captures run on a fixed clock. The bar each ported surface is held to (E1 to E14) is in front-end `stages/f5-android.md`. Client surface gaps found by the three new features are in section 5 (D10 to D13). At 22:00 the combined tree had passed its device suites (43, 12, 5, 11), 76 JVM tests and `preflight-static`; its capture tour is being rerun after a tooling failure cut it off. The design of every phone screen, its bar and the phases P0 to P7 that finish the programme are in [`phone-experience.md`](phone-experience.md); the bar is the shared [`../experience-standard.md`](../experience-standard.md), which replaces the E1 to E14 named above. **Stopped by the owner on 2026-11-30 08:00** with all seven Compose features on template `future` (`fe72a146`), the client surface gaps closed on core `future` (`e6f8b2f83b`), two of the three spike conditions closed and the keyboard one waiting on the owner, and no screen yet drawn by Rune on the phone; the exact state is section 7 of [`phone-experience.md`](phone-experience.md) |
| M4 Build and distribution | Android written on 2026-11-30 and not yet compiled (template `958a2bb5`, mobile session lane M-2): the app has one native library, `libsystemprompt_ui_android.so`, the Rune host linking the binding crate; a release build signed from an untracked keystore (`scripts/mobile/release-keystore.sh` makes a throwaway one) and refused without signing input; a release job that is a dry run; the managed-configuration schema (`instance_address`, `manifest_key`, `other_instances_allowed`); `scripts/mobile/release-install.sh`, which installs the release APK from the instance's download route on a wiped emulator and signs in. There is no per-build feature subset and no AAR on Android any more: the host links every slice and a fork narrows it in the host manifest. First run at the mobile session's milestone 3. iOS: unsigned simulator builds only; signing, TestFlight and Apple Business Manager are decision 10 and need an Apple developer account |
| M5 Parity and proof | Groundwork written on 2026-11-30 and not yet run (mobile session lane M-3). Core `634fdf3d28`: the 28 scenarios as data under `crates/tests/mobile-feature-tests/scenarios` with one runner through `systemprompt-mobile`, failing on an unscripted request or an unconsumed script, plus scenario 29 for a single-feature composition (asserted at the instance's policy, since Cargo unifies features across the test workspace). Scenario 2 (passkey) is reported not runnable: the instance has no ceremony. Template `0aeae8b6`: the parity gate reads the phone shell's destination registry (`ui-views/src/phone/destinations.tsv`), and the device tour is data (`scripts/mobile/tour/*.json`) driven by package name and the accessibility tree, since Rune sends Android no element key or resource id. The Compose instrumented suites are deleted with the Compose shell; three platform proofs remain instrumented (Keystore sealer, TLS policy, a paired phone following a run). The index is template `extensions/mobile/shared/scenarios/README.md` |

| M3 on iOS, since 2026-11-30 21:10 UTC | Template `5fb6cb5d`..`35299510` (the phone's screens, avatar, composer and grouped lists in `crates/ui-phone` and `ui-components`), `867b9892` (motion profile, F-D26), `ac0b0a6c` (`phone-*` colour roles), `344afa6f` (keyboard motion and haptics reach the host), `0a5c04a8` (the app is the Rune phone in a UIKit shell). Live on `systemprompt-mobile`: sign-in (address, pairing code, key trust), home, the drawer, chat, approvals, runs, inbox, documents, preferences. **Missing:** Schedules (no route in `ui-phone/src/route.rs`), camera scan, dictation and the push token (empty hooks in `hosts/ios/src/phone.rs`), a tested browser sign-in. The iOS app links core's `systemprompt-mobile` directly, not the template's `systemprompt-mobile-app`, so the Android phone bridge (scan, dictation, push, notification routes) has no iOS side yet; F-D27 puts it behind one trait. CI: the `mobile.yml` iOS job builds and lints, without tests. Detail: [`phone-experience.md`](phone-experience.md) section 8 and template `docs/ui/ios-app.md` |

What this machine cannot prove, and so stays open whatever the table says: a real iPhone (the simulator runs the app since 2026-11-30), a real phone, real push delivery, Android developer verification, any release, and a second brand (harness S5).

Hosted runs on 2026-11-29: template Gates, Mobile, Harness and Flavours green at `934169bf`. Core CI green at `d3ea2fabb0` (the CI fixes of `lane/m-ci1` and the ten security fixes); Quality failed there on one broken documentation link, fixed in `e8df358a0e`, whose runs have not been read yet.

Three sessions write `future`: the harness session pushes core and owns stage S4 on the server (the six medium findings, schedules, model calls in the server's process, a real Remote session); a front-end session owns theming; the mobile session owns the template's mobile paths and the phone client crates, and hands validated core commits to the harness session.

Update this table in the commit that closes a stage.
