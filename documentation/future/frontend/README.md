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
| F0 Foundations and pin | Waves A and B in on template `future` (`6f523aa7`): the `extensions/ui` workspace on Rune `7b4354bb`, the pin gate (G10), a hello host with the headless flags and a tree test, and the `UI` workflow, green on Linux, Windows and macOS at `5adaca86`. A pinned headless image on lavapipe (`extensions/ui/tools/headless/`) rendered the hello host 20 times in each of four cells with no differing pixel and a byte-identical tree (`docs/ui/headless-variance.md` in the template); exact match inside the image is proposed for G7 and waits on a person (F-O3). Three spikes compile and pass headlessly (`extensions/ui/spikes/{ime,a11y,preview}`); none has been exercised with a real input method, screen reader or browser. Rune at the pin has an Android host and no iOS host (`docs/ui/phone-hosts.md`). Not closed: the hosted run of the new snapshot job, and the passes on real machines |
| F1a Theme source and generated web CSS | In on core `future` (`85ce9a01f1`) and template `future` (`453752b2`), hosted proof of that template commit pending. Core: the crate `systemprompt-theme` with the extended declaration (extra colours, gradients, corner sets, per-scheme and named shadows, open scales, fluid type, motion timings, contrast waivers) and `css_table`, 67 tests. Template: `extensions/ui/themes/{systemprompt,graphite}/theme.json`; `tools/themegen` writes the web token files into `storage/files/css` (545 names; 32 layout constants are hand-written in `core/layout.css` and `admin/01-layout.css`), the Android and iOS colours and the schema; gates G1, G2, G4, G5, G6 and G9 are on the gate list; both phone hosts read `extensions/ui/generated/`; the admin console follows the dark scheme. Checked on a running server in a headless browser, light and dark, public and admin: clean after one fix round for the dark header, the wordmark and three small items. The site's white on orange and 20 related pairs are carried as dated waivers (F-O5). Not run: iOS (needs a Mac) |
| F1b `ui-theme` | In on template `future`. `extensions/ui/crates/ui-theme` turns a resolved theme into Rune's `Theme` and every `Kit` field, with `DiffColors`, `SyntaxColors` and `Motion`; fonts embedded from the theme directory; a theme file loads at run time through the same path; G8 as a test (every declared token read, no kit field left neutral outside a listed allowlist); a kit snapshot per theme and scheme (compared on Linux; the toolkit fills some fields from the host); spring parity with Rune to 1e-3. The hello host draws in our theme in both schemes and brands. The GPUI shell reads the same theme files through `systemprompt-theme` and its hand-typed palettes are deleted (563 harness tests) |
| F2 Components and gallery | In progress. On template `future`: 22 control and surface components on rune-kit in `ui-components`, tokens only, with 70 headless tree tests. Merged locally: markdown, the code block and the diff view (10 tests). On core `future` (`6e2d2652f7`): frame, title bar, sidebar, session header and diff screen models in `systemprompt-harness` `client::screen` behind the feature `client-screens`, 25 tests; transcript, composer and the page models are not moved yet. Running: the gallery with its tour and tree assertions (G7), and the GPUI shell's views switching to the core models |
| F3 Desktop screens | Not started |
| F5 Android on Rune | Not started |
| F6 Runtime themes and forks | Not started |
| F7 iOS (gated) | Not started |
| F8 Close | Not started |

Update this table in the commit that closes a stage.
