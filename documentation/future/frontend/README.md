# Front end: one theme source and one way of writing screens

> **Not current functionality.** Everything under `documentation/future/` describes
> work that is designed but not built. Nothing here is shipped, and nothing here
> has been built or run. For what the platform does today, see
> [`documentation/`](../../README.md).

This directory is the specification and the staged sequence for moving the
`future` branches off three UI codebases (the GPUI desktop shell, deleted on
2026-11-30 at template `798bec04`, Jetpack Compose and SwiftUI) onto Rune, a pinned window toolkit that draws the same
Rust view functions on Linux, Windows, macOS, Android and iOS (the iOS gate was met on the simulator on
2026-11-30). One theme declaration feeds every surface, including the web console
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
| [`architecture/05-native-feel.md`](architecture/05-native-feel.md) | **Read first.** The native bar N1 to N13, the only motion allowed, the defect register, how it is validated |
| [`architecture/06-layout-and-appearance.md`](architecture/06-layout-and-appearance.md) | Layout and appearance options: the Settings choices for layout, colour theme, type, motion and notifications, how they are built, what is left out |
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
| F-D5 | iOS is a gated stage; until the gate opens iOS has no theme of its own, only generated colours. **Gate met on the simulator on 2026-11-30**: the iOS app is the Rune phone (`crates/ui-phone`) with the `phone-*` colour roles |
| F-D6 | The preview pane has no embedded web view; it opens in the system browser (amends harness D40) |
| F-D7 | Pixel references are advisory until F0 measures headless variance; the element tree is the hard gate |
| F-D12 | The accent is split by use: brand orange decorates; fills under white text use orange 700; accent-coloured text uses orange 800 light, 300 dark. Admin, desktop and phone; the public marketing pages keep the site's values (closes F-O5) |
| F-D13 | The admin console follows the system dark setting |
| F-D29 | Whatever blocks a conversation (an approval, a question, sign-in expired, the revert review, offline, a failed send) takes the composer's place; one union, selector, frame and owner, and Escape never denies (2026-12-01) |

Detail, alternatives and the open decisions are in [`risks-and-decisions.md`](risks-and-decisions.md).

## Status

**State on 2026-12-01 08:30 UTC.** Template `future` carries every theming lane of the day at `1a9f4433`: the reading column, effects and the picker (P1 to P3), side tabs (L1), the Appearance preferences (L2), 31 colour themes switched at run time (L3, F6a), pointer shapes (L5), the preferences taking effect (L6) and the proof rules, audit table and 19 gallery stories (T5a). The Windows accent is on the Rune fork. It all type-checks; `ui-test` ran once (1000 pass, 38 fail), theming's failures are fixed and one fix is not re-run. None of it can be reached in the real window until harness wires requests 1 to 9 (master plan section 11), no row of NF-40 to NF-48 has a capture, and the tour's expectations are stale. The state sheet, the re-record, `preflight-static` and a Windows walk wait on the owner allowing validation.

**State at 07:30 UTC, kept as the record.** Nothing is shipped. Template `future` is at `dcf77fbb` and later; every workspace pins core `649e3c1a34` since template `2a039e59`. Stage F3-N runs first. The GPUI shell was deleted on 2026-11-30 (template `798bec04`); the one desktop app is the Rune host. Decision F-D26 (the owner, 2026-11-30) made the native bar Fluent and replaced "still by default": Regular and Wide navigate by tabs across the top and a Home page, Compact keeps the drawer, and the model picker is a centred modal dialog. The scripted Windows walk (`scripts/harness/walk`) passed sign in, new session, send, stream, approve and deny, the picker and restore at template `5740346b` and at `8f9aae69` in light and dark; theming's read of the Fluent frames is register rows NF-40 to NF-48 (`architecture/05-native-feel.md` section 5.3). The tour's expectations were last recorded at template `cd047ebc`, before the Fluent commits, and `tools/motion-audit` still encodes the pre-Fluent table: both are theming lane T5, open. The live window has Settings, Notifications and Brain; Governance, Drive, the palette, a details panel, an account menu and toasts are written and not yet compiled. Layout and appearance options are specified in `architecture/06-layout-and-appearance.md`, and F6a (built-in colour themes switched at runtime) is open now. The paragraphs and tables below are the record of 2026-11-30 and are not rewritten.

The tables below record the state at the owner's stop, 2026-11-30 08:10 UTC.

**Priority changed, 2026-11-30 10:30 UTC (F-D23).** The owner used the desktop harness beside a native reference app and found it "a toy": stock look and layout bugs in the shipped GPUI shell, and Rune screens that are over-animated and over-labelled because the UX bar asked for it. **Stage F3-N, native feel, now runs first** and everything else in this set is paused behind its gate: the standard is [`architecture/05-native-feel.md`](architecture/05-native-feel.md) (N1 to N13 since F-D26, the allowed motion, 22 registered defects, the side-by-side validation), the lanes are at the top of [`stages/f3-desktop-screens.md`](stages/f3-desktop-screens.md). The wave table below resumes after that gate, with its flights, rolls and slides withdrawn.

**F3-N, theming half, 2026-11-30 14:30 UTC.** Theming's three milestones have run on template `55b2aed7`: `ui-check` clean, `ui-test` 775 pass and 0 fail, the desktop tour green over 63 states and 1512 cells with the ledger at 80 known failures (187 at the start of the day), and `ui-views` type-checking for Android (blocker B1 closed). After the owner's review of the installed Windows build, theming's rows of the register (NF-23, NF-24, NF-25, NF-27 foot, NF-28 to NF-34, the NF-39 checks) and decision 18 (the system face for interface text, the brand face for the wordmark only) are on `future` and visible in the harness session's captures of `55b2aed7`. **No NF row is closed**: each waits for the owner to read a capture (`05-native-feel.md` section 6, item 6). `preflight-static` is red on lint findings in the hosts, `extensions/harness` and the phone views; one finding is theming's (`TranscriptIntent::DenyWithFeedback`, touch only, wants a decision). The [master plan](../README.md) is current; lane table: [`stages/f3-desktop-screens.md`](stages/f3-desktop-screens.md).

**After the stop (integration, 2026-11-30 09:00 UTC).** Template `future` is `6e9c8e6a`: lane V1 is merged (the `look.rs` conflict resolved by dropping the unused `key_hints`, `frame/window.rs` split into `frame/reading.rs`), the root, tests and mobile workspaces pin core `e6f8b2f83b`, and `preflight-static`, `ui-check`, `harness-check`, `mobile-android-check` and the root build pass locally. Core `future` carries F3-C2. F5 condition (b) is closed by the owner (F-D22). The table below is the state at the stop; the [master plan](../README.md) is current.

**Heads at the stop.** Template `future`: `e6f7b74f`. Core `future`: `e6f8b2f83b`, with lane F3-C2 (`f8d356acbe`) handed to the harness integrator and not yet pushed. UI workspace pin: core `cb166998bf`. Root, tests, mobile and `bridge/CORE_REF`: `ddb65cb0bf`. Desktop shell: `e6f8b2f83b`.

| Stage | State | What is on `future` | What is not |
|---|---|---|---|
| F0, F1a, F1b | In, proven hosted | Rune pin and headless image; one theme file per brand generating web CSS, Android and iOS resources (colour, type, fonts, shape, spacing, neutrals); accent split by use (F-D12); theme valid against core `cb166998bf` with scenes, stagger, shapes and declared bounce | Scene and stagger CSS variables (core targets exist only in F3-C2) |
| F2 Components | In | The kit with motion, notched surface, drawer, command palette, toasts, skeletons, split pane; one grammar: type roles, chip, three notices, spinner, focus ring, keycaps, the real brand mark | `Banner` and `Badge` still exist because lane V1's views (not landed) remove their last users; focus ring stories for three components only; the caret overlaps placeholders (Rune, `runtime/selection/caret.rs:274`) |
| F3 Desktop screens | First pass built, **below the bar** | Views for all five groups in `ui-views` (frame, transcript and composer, docks and pickers, sign-in, settings, governance, notifications, Drive, Brain) building and testing as one crate; lanes V2, V3, V4 of the design-unification round merged (docks and pickers on one approval card and bottom sheets; sign-in with a fixed surface; settings as one column; governance as a live line and a detail; one error grammar; Drive and Brain on chips) | Lane V1 (frame and conversation onto the kit grammar, focus returning to the composer) is on `lane/v1` `d441f815`, **not merged**: it conflicts with V2 in `ui-views/src/look.rs` and `frame/window.rs` is 311 lines against the 300 limit. Not started: the governance line mounted in the header, a real inspector (it is placeholder copy), one-row Compact header, the streaming design, message actions, the Wide layout, large-text rendering. The old GPUI shell is untouched and still the shipped desktop app |
| F3 proof | Machinery in, results red | State tour: 65 states, 1,560 cells, about one minute. Motion audit tool with ten frame and conversation flows. Gates U-intent, U-strings, budgets, ledger | `tour/KNOWN.tsv` lists **233 dated known failures**. **All ten motion-audit flows fail** U1 or U2 and none has been fixed. Tour expectations were **not re-recorded** after V2 to V4 merged, so the hosted UI workflow is expected red on `e6f7b74f` until `tour.sh --states-update` is run and read. Old tour rows ported: 25 of 58. Budgets are provisional, never frozen from a hosted release run |
| Review | Done once | Independent review, 2026-11-30: no group reaches 8 of 10 on every rubric line; most lines 5 to 7. Verdict: "a competent, state-complete functional prototype. Not elite." Two phone reviews by the mobile session; second review items R3 to R5 and n1 to n5 open | No owner sign-off (U12) on any wave. No second independent review |
| Web console | In, green | Route manifest over 63 pages walked for shell, focus, density at four widths, layout shift and axe in light and dark; command palette, shortcut sheet, view transitions, optimistic actions with undo; layout waivers 76 to 6 (six detail pages with no seed data); web unit tests 903; browser suite 308 passed locally twice | Container queries were tried and removed (layout shift under load); six waivers; analysis-report seed needs an AI job |
| F5 Android | Gated on the owner | Android host from lane F5-A0: accessibility tree at launch, composer lifted over the keyboard, debug build, reduced motion followed. Owner conditions (a) and (c) closed | Condition (b), the keyboard's pixels over the Rune surface, cannot be captured on this emulator: owner to accept the layout proof or wait for a device. `ui-views` does not build for Android until it depends only on `systemprompt-screens` (F3-C2, then F3-C3). No screen is ported; the Compose app is the shipped phone app |
| F7 iOS | In part, on the simulator | Template `e79f479a`, `0a5c04a8`, `344afa6f`: F7-A1 spike PASS; F7-A2 host `extensions/ui/hosts/ios` drawing `crates/ui-phone` live in a UIKit shell | The L2 stage gate; Schedules, push, scan, dictation; a signed real-iPhone VoiceOver and keyboard pass; F-D27, one phone shell for both platforms |
| F6, F8, wave 12 | Not started (the GPUI shell was deleted early, inside F3-N, on 2026-11-30 at template `798bec04`) | | Runtime themes, close-out |

**Hosted, last complete runs.** On `f1f18084`: Mobile green; Gates green except Lint, which failed on a race in `check-intent-coverage.sh` (fixed in `0f0f9bb5`); Harness red on the shell's theme build (fixed by the shell pin in `d8b634fe`). Runs on `e6f7b74f` were in progress when this was written; expect UI red for the reason above.

**Core lanes.** F3-C0 on `future`. F3-C2 (screens crate, screen states, additive fields, theme targets) with the integrator. F3-C3 (plain engine types moved down so the views need no engine; permission request rule, grant, agent, expiry) not opened.

## Waves

Every screen is held to the UX bar U1 to U12 ([`architecture/04-ux-bar.md`](architecture/04-ux-bar.md)). At most four lanes open, two compiling; the wave gate runs on the merged tree before the push.

| Wave | Stage | Work | Gate |
|---|---|---|---|
| 7 | F3 | The bar as machinery (UX-K kit motion and missing parts, UX-G gates and audit tool, F3-C0 core models), the frame (F3-A1, F3-A2), Compose tokens (F1a-B6) | U1 to U11 green for the frame group, hosted; owner sign-off (U12) |
| 8 | F3 | Transcript and composer; web console W1 | Group rows ported; U1 to U11 green; console checks green in e2e; sign-off |
| 9 | F3 | Docks and pickers; web console W2 | As wave 8 |
| 10 | F3 | Settings, sign-in, governance, notifications; web console W3 | As wave 8 |
| 11 | F3 | Drive and Brain; web console W4 | As wave 8 |
| 12 | F3 | F3-Z, serial: whole-app motion audit, reduced-motion matrix, cross-group flows (the GPUI deletion was done inside F3-N on 2026-11-30) | `grep -r gpui` empty; `cargo deny` without the nine advisories |
| 13 | F5 | Android host in the real app, after F5-A0 closes the three caveats | Release native code on the emulator; size and cold-start budgets recorded |
| 14 | F5 | Approvals and runs on Rune | Compact column green headless |
| 15 | F5 | Chat, sign-in and home, then inbox, documents, preferences; Compose removed | Instrumented suite on the emulator; TalkBack pass by a person |
| 16 | F6 | F6a built-in colour themes switched at runtime (open now); F6b instance-delivered themes, fork fixture, fork guide (parallel with F5) | Fork fixture passes G1 to G10 and U1 to U11 with only `themes/` changed |
| 17 | F8 | Gates permanent, runbook, exemptions empty or dated | `just lint-gates` lists G1 to G10 and U1 to U11 |

Update these tables in the commit that closes a stage.

## Waits on a person (2026-11-30)

- Decided 2026-11-30: F5 condition (b) is accepted on the layout proof (F-D22); a real-phone check stays an F5 exit criterion.
- Owner: confirm provisional decision D55 (the dependency-light `systemprompt-screens` crate).
- Owner: a run is shown as a session with a mode chip, with Schedules as a sidebar destination (taken by the two sessions, reversible; the sidebar half is superseded on Regular and Wide by F-D26).
- Owner: sign-off per wave (U12); none given.
- Owner: console type scale, pixel tolerance, list timestamps (unchanged from 2026-11-29). The timing of the GPUI deletion was settled by F-D24; the shell was deleted on 2026-11-30.
- A person: screen-reader and input-method passes on real machines and a phone; font licence texts; a real iPhone for the iOS exit (the simulator build runs on the Mac since 2026-11-30).
- Upstream (Rune at the pin): no finger velocity on release, no drag-driven shared-element flight, no predictive back, a reversed flight keeps its outbound velocity (`runtime/motion/flights.rs:387`), a flight scales its children (`flights.rs:408`), the caret is drawn over a placeholder.

## What to do next, in order

0. **Stage F3-N, native feel** (lanes N-A to N-E), to its signed gate. The steps below resume after it and are re-read against `05-native-feel.md` first.
1. Run `tour.sh --states-update` on template `future`, read the diff, delete the `KNOWN.tsv` rows that now hold, push; confirm all five workflows.
2. Done on 2026-11-30 (`6e9c8e6a`): lane V1 landed. Remaining from it: delete `Banner` and `Badge`, and run the crate's tests.
3. The measured debt: the ten motion-audit flows, then the remaining known failures.
4. The review's headline gaps: governance line in the header, a real inspector, streaming design, Wide layout, large text.
5. F3-C3 in core, then `ui-views` onto `systemprompt-screens` only, then the Android host back onto `ui-views`.
6. A second independent review; only then an owner sign-off request.
