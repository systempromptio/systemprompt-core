# Front end: one theme source and one way of writing screens

> **Not current functionality.** Everything under `documentation/future/` describes
> work that is designed but not built. Nothing here is shipped, and nothing here
> has been built or run. For what the platform does today, see
> [`documentation/`](../../README.md).

This directory is the specification and the staged sequence for moving the
`future` branches off three UI codebases (the GPUI desktop shell, Jetpack
Compose and SwiftUI) onto Rune, a pinned window toolkit that draws the same
Rust view functions on Linux, Windows, macOS and Android, with iOS behind a
gate. One theme declaration feeds every surface, including the web console
and public-site CSS, which become generated files.

It follows the conventions of the harness set ([`../harness/`](../harness/README.md)):
stages split into waves of parallel lanes with owned paths, and costly
validation once per stage. The operating model (lanes, hand-off notes, the
three validation levels, decisions reserved to people) is the harness's:
[`../harness/stages/operating-model.md`](../harness/stages/operating-model.md).

## The intended state

| | North star | Proven by |
|---|---|---|
| N1 | **One source.** One theme declaration per brand, as data. No colour, size, radius, shadow, font or duration is typed anywhere else | G1, G2, G4, G5 |
| N2 | **One implementation.** One Rust crate turns the declaration into the toolkit theme. Every surface runs that same code; web gets generated CSS from the same resolver | G8, G9 |
| N3 | **One front-end approach.** Screens are Rune view functions in shared crates, laid out by size class for desktop and phone. No gpui-kit, no Compose or SwiftUI screens | G6 |
| N4 | **Motion is a token.** Every transition names a motion token; reduced motion is honoured everywhere | G5, motion audit |
| N5 | **Proven by machine.** Every screen state is rendered headlessly per scheme, brand and size class, with the element tree and contrast checked on every push | G3, G7 |
| N6 | **A fork rebrands with data only.** Changing `themes/<brand>/` is enough | F6 fork fixture |

Gates G1 to G10 are in [`testing/01-gates.md`](testing/01-gates.md).

## Layout

| Path | Purpose |
|---|---|
| [`stages/overview.md`](stages/overview.md) | **Start here to do work.** Stages F0 to F8, what depends on what, what runs in parallel |
| `stages/f0-…` to `stages/f8-…` | One file per stage: waves, lanes, owned paths, gates, exit criteria |
| [`architecture/01-theme-source.md`](architecture/01-theme-source.md) | The theme declaration, its resolution in core, the generated outputs, what it replaces |
| [`architecture/02-rune-integration.md`](architecture/02-rune-integration.md) | The `extensions/ui` workspace, the pin, how a resolved theme becomes Rune's `Theme` and `Kit`, the hosts |
| [`architecture/03-motion.md`](architecture/03-motion.md) | Every transition in the product, named once with its token; reduced motion |
| [`testing/01-gates.md`](testing/01-gates.md) | G1 to G10: what runs, when it fails, the stage that introduces it, exemptions, what needs a person |
| [`testing/02-headless.md`](testing/02-headless.md) | The headless contract, the tree assertions, the matrix, and the development flow |
| [`risks-and-decisions.md`](risks-and-decisions.md) | Pinning risks; decisions taken and open; what this set reversed or amended elsewhere |

## Decisions

| # | Decision |
|---|---|
| F-D1 | Rune is pinned to one upstream commit and appears only in the template's `extensions/ui` workspace. Core links no window toolkit |
| F-D2 | The theme source is OKLCH JSON, one file per brand, resolved by pure functions in core |
| F-D3 | Web console and public-site CSS tokens are generated from the same source; a hand edit fails a gate |
| F-D4 | Android screens are drawn by Rune; Kotlin is a thin host (reverses mobile M2 for Android) |
| F-D5 | iOS is a gated stage; until the gate opens iOS has no theme of its own, only generated colours |
| F-D6 | The preview pane has no embedded web view; it opens in the system browser (amends harness D40) |
| F-D7 | Pixel references are advisory until F0 measures headless variance; the element tree is the hard gate |

Detail, alternatives and the open decisions are in [`risks-and-decisions.md`](risks-and-decisions.md).

## Status

| Stage | State |
|---|---|
| F0 Foundations and pin | Wave A in on template `future`: the `extensions/ui` workspace on Rune `7b4354bb`, the pin gate (G10) on the gate list with its self-test, a hello host with the headless flags and one in-process tree test, and the `UI` workflow, green on Linux, Windows and macOS at template `5adaca86` (hello window built and launched on all three; the snapshot job rendered on lavapipe). Wave B open as lanes on 2026-11-29: the pinned headless container with the 20-run variance report, and the three spikes (input methods, the accessibility tree, the preview pane) with the phone-host finding |
| F1a Theme source and generated web CSS | Wave A in on core `future` (harness sub-stage S5-C2a): `systemprompt_harness::theme` holds `ThemeDecl`, `resolve`, `validate`, `spring_css_linear`, `digest` and the schema emitter; 33 unit tests, byte-exact against the palette script's own inputs and within 1e-3 of the toolkit's spring. The accent, the fonts, the neutrals and the module's home were decided on 2026-11-29 (F-D8 to F-D11 in `risks-and-decisions.md`). Wave B open as lanes on 2026-11-29: the module moves to its own crate `systemprompt-theme` (`crates/shared/theme`), and the two theme declarations are transcribed in the template (`extensions/ui/themes/`) |
| F1b `ui-theme` | Not started |
| F2 Components and gallery | Not started |
| F3 Desktop screens | Not started |
| F5 Android on Rune | Not started |
| F6 Runtime themes and forks | Not started |
| F7 iOS (gated) | Not started |
| F8 Close | Not started |

Update this table in the commit that closes a stage.
