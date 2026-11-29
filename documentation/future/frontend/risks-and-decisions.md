# Risks and decisions

## 1. What was verified, and what was not

- Nothing in this set has been built or run.
- Counts of today's code were measured in the template's `future` worktree on 2026-11-29 (`architecture/01-theme-source.md` section 1): 105 view files under `extensions/harness/views` import the toolkit (139 files across `extensions/harness`); 13 component files in `shared/src/components`; 53 Android tests (29 instrumented, 24 JVM unit); 58 tour rows, 30 of them manual.
- `deny.toml` lists nine advisories reached through the toolkit, of which three are Linux only (`zvariant`, `zbus_names`, `zvariant_derive`).
- Rune facts were read at commit `7b4354bbbab514357c23e9eee29f9aa67cadac09`; what headless offers and what is an F0 question is in `testing/02-headless.md` section 1.

## 2. Risks of pinning upstream without a fork

| Risk | Mitigation |
|---|---|
| An upstream bug we cannot fix | Wrap or replace the component in `ui-components`. As a last resort, a dated entry in an inert patch table pointing at a commit, in the style of the unreleased-core patch; G10 fails when it expires |
| A pin bump breaks screens (about 60 upstream changes a day, no releases) | Bump on a fixed fortnightly cadence through `scripts/rune-bump.sh`, which updates the rev and patch list and runs the full G7 matrix. Hold the pin if it fails |
| Android has no Gradle package, minimum SDK or Keystore support upstream | We own the Gradle host. The F5 entry spike decides; Compose is removed feature by feature, never all at once |
| Input methods and screen readers | F0 spikes; a signed checklist per operating system in every wave |
| Headless output varies by driver | Pinned container, embedded fonts only, `--settle`; tree assertions are the gate |
| iOS never meets its gate | The scaffold keeps generated colours; the product ships without iOS |
| A young toolkit maintained by another vendor | MIT licence; the pinned commit is always buildable from our lockfile |

## 3. Decisions taken, 2026-11-29

| # | Decision | Alternative declined |
|---|---|---|
| F-D1 | Rune pinned to one upstream commit, only in the template's `extensions/ui` | A fork of our own; Rune in core |
| F-D2 | Theme source is OKLCH JSON per brand, resolved and validated in core | Rune's hex theme files as the source; a palette generated from web CSS |
| F-D3 | Web console and public-site CSS tokens are generated; a hand edit fails G2 | Retiring CSS tokens with the web tree |
| F-D4 | Android screens are drawn by Rune; Kotlin is a thin host | Keeping Compose screens |
| F-D5 | iOS is a gated stage (F7): opens when Rune at our pin has an iOS host with text input and VoiceOver | SwiftUI screens meanwhile |
| F-D6 | The preview pane opens in the system browser; no embedded web view | The platform's web view in the shell |
| F-D7 | Pixel references advisory until F0 measures variance; the element tree is the hard gate | A pixel gate from the start |

## 4. Decisions open

| # | Decision | Recommendation | Needed by |
|---|---|---|---|
| F-O1 | The canonical accent: red `oklch(0.535 0.200 29)` or the orange (`theme.yaml` `themeColor: "#f79938"`) | From the owner | F1a wave B |
| F-O2 | The font pair: Inter with a mono, or OpenSans (body today) with Inter (headings today) | From the owner | F1a wave B |
| F-O3 | Pixel tolerance for G7 | From F0's variance report | F0 gate |
| F-O4 | Where the theme module lives. It is `systemprompt_harness::theme` today; that crate with no features pulls 219 crates (`tokio`, `systemprompt-device`, `systemprompt-models` among them) and the theme code needs `serde`, `serde_json`, `schemars`, `sha2` and `thiserror`. Either it moves to a small shared crate of its own (a ninth device crate, against the decided eight), or `tokio` and `systemprompt-device` become optional in the harness crate | From the owner of the crate list | `themegen` in F1a wave B |

## 5. Reversed or amended elsewhere, 2026-11-29

| Where | Was | Now |
|---|---|---|
| Mobile M2 (`../mobile/risks-and-decisions.md`) | Shared Rust core with SwiftUI and Jetpack Compose | Reversed for Android (F-D4); iOS gated (F-D5) |
| Mobile M14, harness D31 | The shared client layer is state machines; each surface shapes its own screens | Amended: the state machines stay, and screens are now shared Rune view functions in `ui-views`, laid out by size class. A fork redraws a screen in its own `ui-views` |
| Harness risk 8 | Toolkit pinned exactly; five advisories | Amended: gpui-kit is removed in F3-Z; the new pin is Rune (section 2); nine advisories leave with gpui |
| Harness D40 | Preview pane in the platform's web view | Amended by F-D6 |
