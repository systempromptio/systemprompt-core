# Scenarios and UI tests

## 1. The scenario set

Each scenario is data: the scripted instance's configuration, the steps taken through the shared core's public surface, and the expected facts afterwards (what the core reports, what the instance received). The same scenario backs a UI test on each platform where it has a screen.

| # | Scenario | Proves | Screen |
|---|---|---|---|
| 1 | Discover an instance and sign in with the browser flow | PKCE; token sealed; session reported | Sign-in |
| 2 | Sign in with a passkey | The ceremony round trip; association document consulted | Sign-in |
| 3 | Pair by code | The link exchange; no password typed | Sign-in |
| 4 | First manifest: key trust prompt, accept | Trust on first use; policy applied | Sign-in |
| 5 | Manifest signed by a changed key | Sync stops until trusted; nothing applied | Preferences |
| 6 | List agents and open a chat; streamed reply | Stream consumed; message stored | Home, Chat |
| 7 | Stream dropped mid-reply | Resume from the cursor; no duplicate, no gap | Chat |
| 8 | Queue a run and watch it finish | Idempotent queue; events in order; outputs | Runs |
| 9 | List runs with a filter | Paging; only the caller's runs | Runs |
| 10 | Cancel a run | State change observed | Runs |
| 11 | Approval requested, allowed | Pending listed; decision sent once; run continues | Approvals |
| 12 | Approval denied with feedback | Feedback reaches the instance | Approvals |
| 13 | Approval decided elsewhere first | The phone's later decision receives the recorded outcome and changes nothing | Approvals |
| 14 | Approval times out | Shown as denied by timeout | Approvals |
| 15 | Register a push token; token changes | One live token per device | Preferences |
| 16 | A notification while in the foreground | Delivered in-app; no push recorded | Home |
| 17 | A notification while in the background | Push recorded with id, category and collapse key and no content | — |
| 18 | Open from a notification id | Resolved to the right run, approval or document | Navigation |
| 19 | Read a document with comments | Typed read; rendering inputs | Documents |
| 20 | Instance disables a feature through member policy | The feature's entry point is gone | Home |
| 21 | App below the minimum version | Sign-in blocked; update offered | Sign-in |
| 22 | Sign out | Token revoked on the instance; sealed credential removed | Preferences |
| 23 | Credential refused by the instance | Signed out; state says why | Any |
| 24 | Managed configuration locks the instance | No other instance can be added | Sign-in |
| 25 | Attach a photo and a file to a message | Uploaded through the existing routes; referenced in the prompt; placed in the workspace when the session has one | Chat |
| 26 | Attachment over the instance's limit | Refused before upload; the limit shown | Chat |
| 27 | Dictated text | Text supplied by the platform's recogniser lands in the composer and is sent only when the user sends it; no audio request reaches the instance | Chat |
| 28 | Create, pause and run a schedule | A `Remote` session appears when it fires | Runs |

## 2. Running a scenario through the shared core

On the host, in core's test workspace: start the scripted instance; build the phone composition with an in-memory keystore supplied through the platform contract; run the steps through `systemprompt-mobile`'s Rust API; assert the reported facts and the instance's request log; assert no unscripted request and no unconsumed script.

These run fast, on every stage gate, and catch nearly every behavioural defect before a simulator starts. Because the state machines are in core, a scenario also asserts the domain state each surface draws from, so the same assertion covers desktop, iOS and Android.

Each scenario belongs to a feature slice and runs only in compositions that include it; one extra scenario builds a composition with a single feature and asserts the others are absent.

## 3. UI tests

| | iOS | Android |
|---|---|---|
| Framework | The platform's UI testing framework | The platform's Compose UI testing and instrumentation |
| Target | Simulator on a macOS runner | Emulator on a Linux runner |
| Instance | The scripted instance's binary on the runner, reached at the host's address | The same |
| Sign-in | Scenario 3's pairing code, injected as a launch argument that is a real, documented debug-build feature | The same |
| Waits | Accessibility identifiers set when a screen has rendered from core state | The same |
| Push | Not delivered. The background-notification path is exercised by handing the app the notification id directly | The same |

One keeper suite per feature on each platform; a new regression is a new case in that suite.

Amended 2026-11-29. On Android, front-end F5 turns the 53 tests the app has today (29 instrumented, 24 JVM unit) into headless Rust tests over the shared `ui-views` screens at compact size, driven by `--script` against the scripted instance, with tree assertions in place of waits on accessibility identifiers. One emulator smoke run remains per stage gate. A scenario with a screen may end with a tree assertion on it, as on the desktop. iOS keeps the table above until front-end F7.

The launch-argument sign-in exists in debug builds only and is compiled out of release builds by the platform's own build configuration. It is listed in the security review.

## 4. Parity

- A scenario with a screen must pass on both platforms. One platform failing is a defect, not a difference.
- The shared list of screens and states is checked against each app's navigation table at the M3 gate.
- The tour captures the same states on both for a person to compare. From front-end F5 the Android states are headless renders of the same view functions as the desktop's, so parity of structure is asserted on the tree; a person compares looks.

## 5. What automated tests do not cover

Real push delivery; real speech recognition and the real camera (UI tests inject recognised text and a fixture image); biometrics; keystores across a reboot; the system sign-in sheet's real behaviour; installation from the instance and from the beta channel; device-management configuration on a managed phone. Also not covered by headless renders: TalkBack and VoiceOver, input methods and the keyboard, and the system integration the thin host owns. These are the manual walk (`03-evidence.md` section 4).

Amended 2026-11-30. On Android the device tree carries labels only: Rune at the pin sends no element key or resource id, so the tour finds nodes by content description or text, and every ported screen must expose the instance's data that way. The debug-only launch arguments are `debug.instance`, `debug.pairing_code` and `debug.trust_first_key` (accepts a first key, never a changed one); all are compiled out of release builds. Section 2's single-feature composition is asserted through the instance's policy over a full build, because Cargo unifies features across one test workspace. Scenario 28 runs through `RunSchedules`; scenario 2 cannot run until the instance has a passkey ceremony.

Amended 2026-12-01. There are no Compose suites and no instrumented screen suite on Android: the Compose modules are deleted. The Android column of section 3 is now three layers. (1) The shell's own tests, headless on the host: `cargo test -p systemprompt-ui-phone` draws every destination of `extensions/ui/crates/ui-phone` at 390 by 844 from scene data and asserts the tree (labels, touch sizes, contrast, what Back does); 109 tests, and the same crate is what iOS draws, so they hold both phones. (2) The device tour, `scripts/mobile/tour/*.json` driven by `drive.py` against the scripted instance: one part per destination plus sign-in and the shell, every node found by the accessible label the shell draws. (3) Three device proofs that stay instrumented because only a device can give them: the Keystore sealer, the TLS policy, and a paired phone following a run. The scenarios run with `just mobile-scenarios`. On iOS there is one XCUITest per drawer destination since template `aff4e416`.
