# F7. iOS

**Goal.** The Rune phone (`crates/ui-phone`, decision F-D27) behind a thin UIKit host. *(Was: the same `ui-views` crate behind a thin Swift host.)*

**Entry gate, met on the simulator 2026-11-30.** The gate asked for an iOS host with text input and VoiceOver at our Rune pin. The host in our template provides both without forking Rune: `UITextInput` with marked text, the accessibility elements built from the host's list, and the keyboard inset with its duration and curve. Spike verdict PASS on the simulator (template `docs/ui/ios-spike.md`). Not covered there: a real iPhone, VoiceOver with the screen reader running, a hardware keyboard.

**Before the gate opened.** Done in F1a: `extensions/mobile/ios/Design/BrandPalette.swift` deleted, launch colours from `extensions/ui/generated/ios/`. `Design/`, `Features/` and the SwiftUI scaffold were removed in template `0a5c04a8`; iOS has no theme of its own.

**Specification.** `../architecture/02-rune-integration.md` section 5; the app as built: template `docs/ui/ios-app.md`.

## Wave A: spike, then host

| Lane | Repository | Owned paths | State |
|---|---|---|---|
| **F7-A1 Gate spike** | template | was `extensions/ui/spikes/ios/**`; now the `-spike` launch argument of `extensions/mobile/ios` | **Done**, PASS on the simulator (template `docs/ui/ios-spike.md`) |
| **F7-A2 UIKit host** | template | `extensions/ui/hosts/ios/**`, `extensions/mobile/ios/**` | **Done on the simulator** (`e79f479a`, `344afa6f`, `0a5c04a8`): a static library drawing `ui-phone` on live `systemprompt-mobile` state; Keychain through the bindings; haptics; keyboard motion; the browser sign-in's return URL. SwiftUI screens removed |
| **F7-A3 Platform halves** | template | `extensions/ui/hosts/ios/**`, `extensions/mobile/ios/Rune/**`, the bridge trait in `crates/ui-phone` | **Not started.** Camera scan (AVFoundation), dictation (`SFSpeechRecognizer`), APNs token registration, `ASWebAuthenticationSession` for browser sign-in, Schedules in `ui-phone`; the bridge trait is shared with Android (F-D27) |
| **F7-A4 Tests and CI** | template | `extensions/mobile/ios/UITests/**`, `extensions/mobile/shared/phone-script.json`, `.github/workflows/mobile.yml` | **Not started.** One XCUITest per destination against the scripted instance; the iOS CI job runs `mobile-ios-test` |

**Wave gate (L1).** Offline check for the iOS targets.

## Stage gate (L2)

- G6 extended: no SwiftUI view in `extensions/ui/hosts/ios` or `extensions/mobile/ios` beyond the host.
- G7 at compact size, as F5's (`PHONE_PICTURES` from `systemprompt-ui-phone`'s ignored `pictures` test).
- `just mobile-ios-test` and `just mobile-ios-check` green on the simulator at one commit.

## Exit criteria

1. Stage gate green at one commit.
2. A person has signed VoiceOver and keyboard checks on a real iPhone; dated line here.

## Debt removed

SwiftUI screens (done, `0a5c04a8`). Next: the second phone shell `ui-views/src/phone` once Android draws `ui-phone` (F-D27).

## Decisions reserved to people

- Whether the gate is met: met on the simulator; the real-iPhone check is the owner's.
- Apple developer account, signing and the distribution route (mobile decision 10, M3).
