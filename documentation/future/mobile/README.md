# Mobile: iOS and Android apps from the extension

> **Not current functionality.** Everything under `documentation/future/` describes
> work that is designed but not built. Nothing here is shipped, and nothing here
> has been built or run. For what the platform does today, see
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
| M2 Shared core | Not started |
| M3 Native apps | Not started as a stage. Ahead of it, the template's Android app has its first screen: it takes an instance address, discovers the instance through the shared library and shows its name and app entries, or says why it could not. No sign-in, no feature slice, nothing drawn on iOS |
| M4 Build and distribution | Not started |
| M5 Parity and proof | Not started as a stage. Ahead of it, for that first screen on Android: three instrumented tests against a stub instance, a screenshot recipe that captures each state and one against a real instance, and an evidence runbook, all in the template |

Update this table in the commit that closes a stage.
