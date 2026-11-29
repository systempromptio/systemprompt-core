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
| [`../experience-standard.md`](../experience-standard.md) | The shared experience standard (rules E1 to E10, criteria X1 to X19), proposed by the harness integrator on 2026-11-29 for adoption by this set |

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
| F-D12 | The accent is split by use: brand orange decorates; fills under white text use orange 700; accent-coloured text uses orange 800 light, 300 dark. Admin, desktop and phone; the public marketing pages keep the site's values (closes F-O5) |
| F-D13 | The admin console follows the system dark setting |

Detail, alternatives and the open decisions are in [`risks-and-decisions.md`](risks-and-decisions.md).

## Status

As of 2026-11-29. Commits are on template `future` unless marked otherwise.

| Stage | State |
|---|---|
| F0 Foundations and pin | Gate-ready; waits on people. Waves A and B in (`6f523aa7`): the `extensions/ui` workspace on Rune `7b4354bb`, the pin gate (G10), a hello host with the headless flags and a tree test, the `UI` workflow green on Linux, Windows and macOS at `5adaca86`. Headless variance measured: 20 runs in each of four cells inside the pinned lavapipe image, no differing pixel, byte-identical tree (`docs/ui/headless-variance.md`). Three spikes compile and pass headlessly; none has been exercised with a real input method, screen reader or browser. Rune at the pin has an Android host and no iOS host (`docs/ui/phone-hosts.md`). Waiting: the pixel tolerance (F-O3) and the passes on real machines |
| F1a Theme source and generated web CSS | In on core `future` (`85ce9a01f1`) and template (`453752b2`). The hosted proof of template `453752b2` FAILED on the Gates and Mobile jobs, for three causes: a `var()` fallback that the `frontend_standards` test rejects (fixed in `2f7e7b0f`); a Kotlin digest test reading a deleted staging directory (being fixed in lane A11Y); axe contrast failures on 13 admin pages plus one density-bar spec on access control (being fixed in lane A11Y under F-D12). Not green. Not run: the iOS build (needs a Mac) |
| F1b `ui-theme` | In on template `future`, under the same failed hosted proof as F1a. `ui-theme` maps a resolved theme to Rune's `Theme` and every `Kit` field; G8 as a test; kit snapshots per theme and scheme; the GPUI shell reads the same theme files and its hand-typed palettes are deleted |
| F2 Components and gallery | In progress; wave 6 closes it. 25 components in `ui-components` with headless tree tests. Content components (markdown, code block, diff) merged (`4cf34191`). The gallery with 123 stories and the tree tour over 492 cells (both schemes, both brands) merged locally (`90a0b574`). The shell views read the core screen models (frame, title bar, sidebar, session header, diff), merged locally (`0e24fd7b`). The gallery found ten component defects, not fixed yet: select list offset, tooltip placement, dialog body padding, markdown heading sizes, diff views without Tab stops or a label, dividers missing from the tree, menu separator without a key, keys repeated inside components, toast Undo without a key, badges all `status` role ([`stages/f2-components-gallery.md`](stages/f2-components-gallery.md), "Gallery findings"). The transcript, composer and page models are not in core yet |
| F3 Desktop screens | Not started |
| F5 Android on Rune | Entry spike in progress: a Rust host with one headless test and a debug APK, nothing run on an emulator, no verdict. The stage opens only on a spike PASS and the owner's go |
| F6 Runtime themes and forks | Not started |
| F7 iOS (gated) | Gated: Rune at the pin has no iOS text input and no VoiceOver bridge |
| F8 Close | Not started |

Update this table in the commit that closes a stage.

## Waits on a person (2026-11-29)

- Pixel tolerance for G7 (F-O3). Proposal: exact match inside the pinned image.
- The looks of the gallery and of each screen wave.
- Screen-reader and input-method passes on real Windows, macOS and Linux.
- The iOS build of the generated colours, on a Mac.
- F5 go or no-go after the spike.
- The timing of the GPUI deletion (F3-Z).
- The font licence texts, confirmed.
- Docker volumes to reclaim.
