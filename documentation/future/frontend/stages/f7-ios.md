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
| **F7-A3 Platform halves** | template | `extensions/ui/hosts/ios/**`, `extensions/mobile/ios/Rune/**`, the bridge trait in `crates/ui-phone` | **Done on the simulator, 2026-12-01 08:45 UTC** (template `706bab98`, `8472ef31`, merged onto the shell's own device methods in `c5641ea0`; the composer microphone is `bf371119`). Camera scan (AVFoundation) answers `pairing_scanned` or `pairing_refused`; dictation (`SFSpeechRecognizer`) answers `dictation`; APNs registration and the notification permission answer `push_token` and `push_permission`; notification taps go through `open_route`; reduced motion goes through `set_reduced_motion`; browser sign-in runs in `ASWebAuthenticationSession`. Schedules is the shell's (mobile session). Not provable on the simulator: passkeys, a real camera, APNs delivery |
| **F7-A4 Tests and CI** | template | `extensions/mobile/ios/UITests/**`, `extensions/mobile/shared/phone-script.json`, `.github/workflows/mobile.yml` | **Done, 2026-12-01 08:45 UTC** (`aff4e416`). `-reset-state` isolates the UI tests. `DestinationUITests` has one test per drawer destination against the scripted instance. The `mobile.yml` iOS job starts the scripted instance and runs the tests. At `b389b668`: unit 13 of 13; UI 8 of 9, with `testDocuments` skipped because the script does not admit documents |

**Wave gate (L1).** Offline check for the iOS targets.

## Stage gate (L2)

- G6 extended: no SwiftUI view in `extensions/ui/hosts/ios` or `extensions/mobile/ios` beyond the host.
- G7 at compact size, as F5's (`PHONE_PICTURES` from `systemprompt-ui-phone`'s ignored `pictures` test).
- `just mobile-ios-test` and `just mobile-ios-check` green on the simulator at one commit. **Met at template `b389b668`, 2026-12-01 08:45 UTC** (the G7 pictures pass; G6 holds).

## Exit criteria

1. Stage gate green at one commit.
2. A person has signed VoiceOver and keyboard checks on a real iPhone; dated line here.

## Debt removed

SwiftUI screens (done, `0a5c04a8`). Next: the second phone shell `ui-views/src/phone` once Android draws `ui-phone` (F-D27).

## Decisions reserved to people

- Whether the gate is met: met on the simulator; the real-iPhone check is the owner's.
- Apple developer account, signing and the distribution route (mobile decision 10, M3).
