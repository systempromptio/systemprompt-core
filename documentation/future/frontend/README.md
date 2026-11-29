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

Gates G1 to G10 and U1 to U11 are in [`testing/01-gates.md`](testing/01-gates.md).

## Layout

| Path | Purpose |
|---|---|
| [`stages/overview.md`](stages/overview.md) | **Start here to do work.** Stages F0 to F8, what depends on what, what runs in parallel |
| `stages/f0-…` to `stages/f8-…` | One file per stage: waves, lanes, owned paths, gates, exit criteria |
| [`architecture/01-theme-source.md`](architecture/01-theme-source.md) | The theme declaration, its resolution in core, the generated outputs, what it replaces |
| [`architecture/02-rune-integration.md`](architecture/02-rune-integration.md) | The `extensions/ui` workspace, the pin, how a resolved theme becomes Rune's `Theme` and `Kit`, the hosts |
| [`architecture/03-motion.md`](architecture/03-motion.md) | Every transition in the product, named once with its token; interruption; reduced motion |
| [`architecture/04-ux-bar.md`](architecture/04-ux-bar.md) | The UX bar U1 to U12, the owner rubric, the budgets file |
| [`testing/01-gates.md`](testing/01-gates.md) | G1 to G10 and U1 to U11: what runs, when it fails, the stage that introduces it, exemptions, what needs a person |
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

Stock take as of 2026-11-29 20:00 UTC.

| | State |
|---|---|
| Core `future` | `1f915d56e8` pushed: `accent.fill` role, all screen models in `client::screen` (frame, sidebar, header, diff, transcript, composer, governance, brain, drive, settings; 405 harness tests), front-end plan set as of 16:20. CI and Quality green; Supply Chain red on the advisory only |
| Template `future` | `bbcf4859` pushed, hosted run in progress. Previous head `d9b2eb0f`: Mobile (Android and iOS), UI, Harness, Flavours green; Gates green on Static, Lint, Test, E2E (211 of 211) and red only on the advisory |
| F0, F1a, F1b | In and proven hosted. Accent split by use (F-D12) on web, desktop kit and phone; admin console follows the system dark setting (F-D13) |
| F2 | Closed locally, hosted proof running: 24 components, 124 stories, tree tour over 496 cells, primary button fixed on the accent fill, ten gallery findings fixed or pinned to exact upstream lines, GPUI shell reads every screen model from core (501 tests) |
| F3 | Opened, then paused before any edit: lanes F3-A1 (frame views), F3-A2 (state tour machinery), F1a-B6 (Compose type, shape, neutrals). Each holds a written plan; worktrees `lanes/tmpl-f3-a1`, `tmpl-f3-a2`, `tmpl-f1a-b6` at `bbcf4859` |
| F5 | **GO** (owner, 2026-11-29 20:00). Spike PASS on the emulator with three caveats, which must close in lane F5-A0 before any screen is ported or F5 stops and Compose stays ([`stages/f5-android.md`](stages/f5-android.md)) |
| F6, F8 | Not started. F7 (iOS) gated: no text input or VoiceOver bridge at the pin |
| Web console | Tokens, contrast and density checks solid on 13 of about 78 templates. No command palette, skeleton defined but never shown, no optimistic updates, no view transitions, dark mode and widths under 1024 untested |
| Disk | 154 G free. Local server stopped (the harness session needed port 5010) |

Open items carried in: advisory waiver (decided, not applied); two Android waivers for the brand mark (the mobile session is filling it with the fill step); console keeps a fixed type scale, a deliberate parity exception the owner may reverse; three `From` impls owed in core `members::brain`; core has no window-restore or size-class model; G9 cannot see font binaries; the shell is pinned apart from `CORE_REF` until the mobile session pushes the five-workspace re-pin.

## Waves

Every screen is held to the UX bar U1 to U12 ([`architecture/04-ux-bar.md`](architecture/04-ux-bar.md)). At most four lanes open, two compiling; the wave gate runs on the merged tree before the push.

| Wave | Stage | Work | Gate |
|---|---|---|---|
| 7 | F3 | The bar as machinery (UX-K kit motion and missing parts, UX-G gates and audit tool, F3-C0 core models), the frame (F3-A1, F3-A2), Compose tokens (F1a-B6) | U1 to U11 green for the frame group, hosted; owner sign-off (U12) |
| 8 | F3 | Transcript and composer; web console W1 | Group rows ported; U1 to U11 green; console checks green in e2e; sign-off |
| 9 | F3 | Docks and pickers; web console W2 | As wave 8 |
| 10 | F3 | Settings, sign-in, governance, notifications; web console W3 | As wave 8 |
| 11 | F3 | Drive and Brain; web console W4 | As wave 8 |
| 12 | F3 | F3-Z, serial: whole-app motion audit, reduced-motion matrix, cross-group flows, GPUI deletion | `grep -r gpui` empty; `cargo deny` without the nine advisories |
| 13 | F5 | Android host in the real app, after F5-A0 closes the three caveats | Release native code on the emulator; size and cold-start budgets recorded |
| 14 | F5 | Approvals and runs on Rune | Compact column green headless |
| 15 | F5 | Chat, sign-in and home, then inbox, documents, preferences; Compose removed | Instrumented suite on the emulator; TalkBack pass by a person |
| 16 | F6 | Runtime themes, fork fixture, fork guide (parallel with F5) | Fork fixture passes G1 to G10 and U1 to U11 with only `themes/` changed |
| 17 | F8 | Gates permanent, runbook, exemptions empty or dated | `just lint-gates` lists G1 to G10 and U1 to U11 |

Update these tables in the commit that closes a stage.

## Waits on a person (2026-11-29)

- Owner sign-off per wave (U12).
- Screen-reader and input-method passes on real Windows, macOS, Linux and an Android device.
- Pixel tolerance for G7 (F-O3). Proposal: exact match inside the pinned image.
- The timing of the GPUI deletion (F3-Z).
- Console type scale: fixed, or fluid with a new density bar.
- List timestamps. Proposal: relative in lists, absolute in detail.
- The font licence texts, confirmed.
- The iOS build of the generated colours, on a Mac.
- Docker volumes to reclaim.
