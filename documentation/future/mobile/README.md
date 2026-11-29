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
2. **One shared Rust core, two native apps.** Sign-in, sync, typed calls, event streams and a state machine per feature are Rust, written once in core and shared with the desktop harness. SwiftUI on iOS and Jetpack Compose on Android shape and draw their own screens from them.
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
| [`risks-and-decisions.md`](risks-and-decisions.md) | Risks with mitigations; decisions taken and open; what was verified at source |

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
| M2 | Shared Rust core with SwiftUI and Jetpack Compose. **Reversed for Android on 2026-11-29:** Android screens are drawn by Rune from the shared `ui-views` crate and Kotlin is a thin host; iOS is a gated stage (front-end F-D4, F-D5, [`../frontend/`](../frontend/README.md)) |
| M3 | iOS through Apple Business Manager custom apps and TestFlight; Android as a self-hosted APK |
| M4 | Each instance sends its own push notifications |

Further decisions and their alternatives are in [`risks-and-decisions.md`](risks-and-decisions.md).

## Status

| Stage | State |
|---|---|
| M0 Foundations | Done except the iOS binding (XCFramework and Swift package), which needs a Mac: the `systemprompt-mobile` crate, the phone closure gate, phone-target CI jobs and the first UniFFI surface are on `future` |
| M1 Core server | Lanes A1 (contract types), B1 (APNs and FCM channels, `push.yaml`), B2 (migration 035, push tokens, device routes) and B4 (association files, discovery `clients`, the Android package in the release proxy) are on `future` at `c1d24b20a`. B3 (sessions and approvals from a phone) waits on harness S4, and review C2 waits with it. Reviews C1 and C3 found no high finding; what they changed and what they left open is in `risks-and-decisions.md` section 4. The item C1 left open is closed: a provider verdict now revokes the token by its value, so a token the device registered in the meantime is kept. The release routes an anonymous caller reaches carry their own request budget, and the 404 such a caller reads is one fixed message. All of it was exercised on a running instance on 2026-11-27 |
| M1 Core server, later lanes | B3 (sessions and approvals from a phone: remote start, modes, filters, the approvals list) is on `future` at `c6b8ab4f72` behind the Remote switch, which is off by default. Review C2 failed its first pass together with harness reviews S4-D1 and S4-D2 (5 blockers, 10 findings in all); all ten are fixed in `lane/s4-d1f`, merged on the integration branch, not yet pushed. An independent re-review on 2026-11-29 rated nothing high and six medium (`risks-and-decisions.md` section 5, D5); a follow-up lane owes those |
| M2 Shared core | Done for Android, on `future` at `c6b8ab4f72`: typed client calls, the Android platform module, the client state machines for sign-in, session, home and the six features, and the UniFFI surface over them. Independently reviewed; 3 blockers and 7 findings closed. Tests: mobile 48 and 19, client state 40, client phone 23, scripted instance 33; the three Android ABIs check and lint clean. In the template: the binding library, its AAR and the drift gate. **Not done:** the iOS platform module compiles only against a stub SDK and has never run; no XCFramework or Swift package |
| M3 Native apps | Android only. Done and pushed (template `future` at `934169bf`): modules, navigation built from the admitted features, the whole of sign-in (browser, pairing with camera scan, key trust, sync, managed device) and home; 29 instrumented and 24 JVM tests; 29 states captured in light and dark from a 1080 by 2400 emulator. In progress: approvals and runs. Not started: chat, inbox, documents, preferences, the parity gate against `shared/screens.yaml`. Passkey sign-in is absent because the instance has no ceremony for it. Nothing is drawn on iOS |
| M4 Build and distribution | Not started |
| M5 Parity and proof | Not started as a stage. The screenshot tour, the scripted instance and the per-suite instrumented tests it will use exist for what M3 has built |

What this machine cannot prove, and so stays open whatever the table says: iOS at runtime, a real phone, real push delivery, Android developer verification, any release, and a second brand (harness S5).

Hosted runs on 2026-11-29: template Gates, Mobile, Harness and Flavours green at `934169bf`; core Supply Chain and Parity green and **CI and Quality red** at `c6b8ab4f72`. The fixes (`lane/m-ci1`) reproduce and pass every failed job locally except those that need macOS or Windows; they are not yet pushed.

Update this table in the commit that closes a stage.
