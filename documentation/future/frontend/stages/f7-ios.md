# F7. iOS (gated)

**Goal.** The same `ui-views` crate behind a thin Swift host.

**Entry gate.** Upstream Rune at our pin has an iOS host with text input and VoiceOver, verified by a spike (F7-A1). Until then the stage does not open.

**Before the gate opens.** Done in F1a: `extensions/mobile/ios/Design/BrandPalette.swift` is deleted, and the scaffold's launch colours come from `extensions/ui/generated/ios/`. iOS has no independent theme at any point.

**Specification.** `../architecture/02-rune-integration.md` section 5.

## Wave A — spike, then host, two lanes, serial

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F7-A1 Gate spike** | template | `extensions/ui/spikes/ios/**` | Text input and VoiceOver on a Rune surface at our pin. Written result |
| **F7-A2 Swift host** | template | `extensions/ui/hosts/ios/**` | A thin host over `ui-views`; Keychain, push and camera through the bindings; SwiftUI screens and `extensions/mobile/ios/Features/**` removed |

**Wave gate (L1).** Offline check for the iOS targets.

## Stage gate (L2)

- G6 extended: no SwiftUI view in `extensions/ui/hosts/ios` beyond the host.
- G7 at compact size, as F5's.
- One simulator smoke run.

## Exit criteria

1. Stage gate green at one commit.
2. A person has signed VoiceOver and keyboard checks on a real iPhone; dated line here.

## Debt removed

SwiftUI screens.

## Decisions reserved to people

- Whether the gate is met.
