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
| iOS never meets its gate | *Retired 2026-11-30:* the gate is met on the simulator (template `docs/ui/ios-spike.md`, PASS) and the iOS app is the Rune phone (`0a5c04a8`). What remains is a real-iPhone VoiceOver and keyboard pass |
| A young toolkit maintained by another vendor | MIT licence; the pinned commit is always buildable from our lockfile |

## 3. Decisions taken, 2026-11-29

| # | Decision | Alternative declined |
|---|---|---|
| F-D1 | Rune pinned to one upstream commit, only in the template's `extensions/ui` | A fork of our own; Rune in core |
| F-D2 | Theme source is OKLCH JSON per brand, resolved and validated in core | Rune's hex theme files as the source; a palette generated from web CSS |
| F-D3 | Web console and public-site CSS tokens are generated; a hand edit fails G2 | Retiring CSS tokens with the web tree |
| F-D4 | Android screens are drawn by Rune; Kotlin is a thin host | Keeping Compose screens |
| F-D5 | iOS is a gated stage (F7): opens when Rune at our pin has an iOS host with text input and VoiceOver. **Gate met on the simulator, 2026-11-30**, with text input and VoiceOver bridged in our host rather than upstream; the SwiftUI screens are deleted | SwiftUI screens meanwhile |
| F-D6 | The preview pane opens in the system browser; no embedded web view | The platform's web view in the shell |
| F-D7 | Pixel references advisory until F0 measures variance; the element tree is the hard gate | A pixel gate from the start |
| F-D8 | The accent is the site's orange: light `oklch(0.67 0.18 50)`, dark `oklch(0.72 0.17 52)`, meta colour `#f79938`. The source transcribed is the site's own tokens (`storage/files/css/core/tokens-primitives.css`, `--sp-primitive-orange-*`, and `tokens.css`, `--sp-color-primary`). Decided by the owner, 2026-11-29 (was F-O1) | The desktop shell's red `oklch(0.535 0.200 29)` (`#B1221A`), which is now drift and is replaced in F1b |
| F-D9 | OpenSans for body, Inter for headings and brand, the system mono stack (`--sp-font-sans`, `--sp-font-heading`, `--sp-font-brand`). Decided by the owner, 2026-11-29 (was F-O2) | Inter throughout with a bundled mono |
| F-D10 | Neutrals are the site's warm ramp (hue 45 to 70); corners are the site's notched corners (`--sp-corners-{sm,md,lg}`); shadows are the site's warm shadows. The site authors in OKLCH already, so `theme.json` is a transcription, not a redesign. Decided by the owner, 2026-11-29 | The template's HSL brand ramp, which is drift and is replaced in F1a wave B |
| F-D11 | The theme module is its own small crate, `systemprompt-theme` in `crates/shared/theme`, depending on `serde`, `serde_json`, `schemars`, `sha2` and `thiserror` only. Decided 2026-11-29 (was F-O4) Superseded 2026-12-05: the theme declaration lives in the template crate `systemprompt-theme-decl`; core holds no theme crate. | Leaving it in `systemprompt-harness`, which pulls 219 crates with no features; making `tokio` and `systemprompt-device` optional there |
| F-D12 | The accent is split by use. Brand orange, light `oklch(0.67 0.18 50)`, dark `oklch(0.72 0.17 52)`, decorates: borders, focus, icons, highlights. Fills under white text use the site's orange 700, `oklch(0.57 0.16 48)` (4.75:1). Accent-coloured text uses orange 800 on light and orange 300 on dark (the site's `--sp-color-primary-text`). This applies to the admin console, the desktop and the phone; the public marketing pages keep the site's values. The axe check stays as it is. Decided by the owner, 2026-11-29 (was F-O5) | Darkening the brand orange; dark labels on orange; a standing waiver for the pair |
| F-D13 | The admin console follows the system dark setting. Decided by the owner, 2026-11-29 | None recorded |
| F-D14 | F5 is go: Android screens are drawn by Rune, staged, with Compose as the baseline replaced feature by feature. Conditional on the three spike caveats closing in lane F5-A0 before any screen is ported. Decided by the owner, 2026-11-29 20:00 | Keeping Compose screens |
| F-D15 | The UX bar (U1 to U12) covers desktop, Android and the web admin console; the public site is out of scope. Decided by the owner, 2026-11-29 | Holding the public site to the bar |
| F-D16 | RUSTSEC-2026-0620 (`curve25519-dalek` 4.1.3) gets a dated waiver in template `deny.toml`. Reason: 4.1.3 only, reachable only through EdDSA JWTs, and none is constructed. Exit: when `jsonwebtoken` drops `ed25519-dalek` 2. Applied in template commit `cad7f03c` on `future`, not yet pushed; the harness session mirrors it in core. Decided by the owner, 2026-11-29 | Leaving Supply Chain red |
| F-D17 | The web console keeps a fixed type scale, a deliberate parity exception to the native fluid scale. The owner may reverse it (fluid with a new density bar). Recorded 2026-11-29 | A fluid console scale now |

## 4. Decisions open

| # | Decision | Recommendation | Needed by |
|---|---|---|---|
| F-O3 | Pixel tolerance for G7. Measured on 2026-11-29: zero variance over 20 runs in four cells inside the pinned image (template `docs/ui/headless-variance.md`) | Exact match inside the pinned image, goldens re-recorded on any image or Rune move | F2 gate (the gallery) |

| F-O6 | When the GPUI crates were deleted (was wave 12, F3-Z) | Closed by F-D24: the GPUI shell was deleted inside F3-N on 2026-11-30 (template `798bec04`) | Closed |
| F-O7 | List timestamps | Relative in lists, absolute on detail and in the accessibility label | Wave 8 |

F-O5 (white text on the site's orange, 3.17:1 light and 2.62:1 dark) is closed by F-D12.

## 4a. Risks from the F5 spike, 2026-11-29

Each must close before any phone screen is ported, or F5 stops and Compose stays (F-D14).

| Risk | Owner | Closes when |
|---|---|---|
| Accessibility tree empty until the first input frame | Mobile session, lane F5-A0 | The tree is populated at launch |
| On-screen keyboard shown but its inset not proven | Mobile session, lane F5-A0 | A capture shows the keyboard shown and avoiding the focused field |
| Debug native builds crash in the emulator's Vulkan driver | Mobile session, lane F5-A0 | A debug build runs on the emulator (GLES fallback if Vulkan cannot) |

## 5. Reversed or amended elsewhere, 2026-11-29

| Where | Was | Now |
|---|---|---|
| Mobile M2 (`../mobile/risks-and-decisions.md`) | Shared Rust core with SwiftUI and Jetpack Compose | Reversed for Android (F-D4); iOS gated (F-D5) |
| Mobile M14, harness D31 | The shared client layer is state machines; each surface shapes its own screens | Amended: the state machines stay, and screens are now shared Rune view functions in `ui-views`, laid out by size class. A fork redraws a screen in its own `ui-views` |
| Harness risk 8 | Toolkit pinned exactly; five advisories | Amended: gpui-kit is removed in F3-Z; the new pin is Rune (section 2); nine advisories leave with gpui |
| Harness D40 | Preview pane in the platform's web view | Amended by F-D6 |

## Decisions and findings, 2026-11-30

| Id | Decision or finding | By | Status |
|---|---|---|---|
| F-D18 | No bottom navigation on the phone. One layout on every size: a collapsible session sidebar (a drawer at Compact) carrying all navigation, a conversation-first centred column with a docked composer, an inspector that is a pane at Wide, an overlay at Regular and a pushed page at Compact | Owner, 2026-11-29 22:35 | Superseded on Regular and Wide by F-D26 (tabs across the top and a Home page); Compact keeps the drawer |
| F-D19 | A run is a session with a mode chip; Schedules is a sidebar destination | Front-end and mobile sessions | Taken, owner may reverse. The sidebar half is superseded on Regular and Wide by F-D26: Schedules is reached from Home there, and stays a drawer destination at Compact |
| F-D20 | `ui-views` takes screen models only from a dependency-light crate so it builds for Android (core D55, provisional) | Front-end and harness sessions | F3-C2 with the integrator; F3-C3 not opened |
| F-D21 | The experience standard (E1 to E10, X1 to X19) is the shared bar; U1 to U12 are the front-end's gates for it; where both set a number the stricter holds; the standard's flow counts stand | All three sessions | Adopted |
| F-D22 | F5 condition (b), the keyboard, is closed on the layout and window-order proof; a real-phone check stays an F5 exit criterion | Owner, 2026-11-30 | Decided |
| F-D23 | Native feel comes first. The bar in `architecture/05-native-feel.md` (N1 to N13) is checked before U1 to U12 and overrides the motion and material lines of the UX bar and the experience standard; stage F3-N runs before any other front-end or phone work; the reference for feel is a native desktop agent app (OpenCode's desktop app) used side by side | Owner, 2026-11-30 | Decided |
| F-D24 | One app, nothing interim (N13). The GPUI shell is deleted inside stage F3-N as soon as the Rune window covers the core flow (done 2026-11-30, template `798bec04`), and the Compose app is deleted module by module as the Rune phone screens land; neither gets a fix, and no second build, placeholder asset or half-wired destination is committed | Owner, 2026-11-30 (closes F-O6) | Decided |
| F-D25 | The notched corner is the brand mark's and at most one hero surface's, not every card and dialog (amends F-D10; withdraws the review's change 4) | Proposed 2026-11-30 | Owner to confirm |
| F-D26 | Fluent-native with signature moments. The native bar is Fluent: motion tokens `fast` 83, `normal` 167, `slow` 250 and `emphasis` 333 ms, decelerate in and accelerate out; Mica Alt as the window ground and Acrylic on transient surfaces; one connected flight (a session's title from its Home row to its tab and header); a first-show stagger on Home's lists (at most 8 rows, 20 ms apart); four signature moments (thinking shimmer, aurora wash, arrival glow, drop target). Regular and Wide navigate by tabs across the top and a Home page; Compact keeps the drawer; the model picker is a centred modal dialog. Supersedes "still by default" (`architecture/05-native-feel.md` sections 3 and 4) | Owner, 2026-11-30 | Decided |
| F-D27 | One phone shell: `crates/ui-phone`. Since template `5fb6cb5d`..`0a5c04a8` the iOS app draws `ui-phone` on live `systemprompt-mobile` state, while Android draws `ui-views/src/phone` through hand-written feeds (`hosts/android/src/*_feed.rs`) and links `systemprompt-mobile-app`. Android moves onto `ui-phone`; Schedules is ported into it; scan, dictation, push token and notification routes move behind one host bridge trait both hosts implement; `ui-views/src/phone` and the feeds are then deleted (N13) | Owner, 2026-11-30 21:40 UTC | Decided; lane to open |
| F-D28 | The phone's motion profile: finger-driven push, drawer and sheet with a progress-dimmed scrim and velocity release, keyboard-synced docks; no scale, no flights (`architecture/05-native-feel.md` section 7.1). Listed as F-D26 until 2026-12-01, when that number was given to the Fluent decision as the master plan has it | Owner, 2026-11-30 | Decided |
| F-D29 | Whatever blocks a conversation takes the composer's place, as OpenCode does, instead of floating over the transcript above a live composer or sitting in the transcript as a card with buttons. The occupants: an approval (with its widening step), a question, sign-in expired, the revert review, offline and a failed send. One union, `DockRequest` in `ui-views/src/docks/request.rs` (Approval, Question, Review, Notice, with typed notice kinds); one selector, `composer_slot(&DockState)` in `docks/slot.rs`, which every host path asks (the live shell, the tour, later the phone); one frame, `dock_frame` in `ui-components`; one owner, `DockState`, which holds every pending request. The transcript never holds a pending approval: it shows a quiet "Waiting for your decision" marker on the tool row and, after the decision, a record. The rank, one sort in `docks/order.rs`: sign-in expired, review, approval, question, offline, failed send, oldest first within a rank, so an approval or question stays answerable offline. Keys: Enter allows once, `a` always allows (a rule preview, then confirm), `d` denies, `r` denies with a reason (a second stage with a text field), `[` and `]` move through the queue. Escape backs out of a stage or lowers the Compact sheet and never denies. The deny reason reaches the engine. Typed adapters from the engine's permission and question asks and governance's approval view; a shared core envelope is open. Amends `architecture/05-native-feel.md` sections 4.1 and 4.2 (the permission request is not a dialog), `mobile/phone-experience.md` section 3 (held calls), harness composition contract section 3 (the `dock` mount point) and `experience-standard.md` section 5 (the flow counts) | Owner, 2026-12-01 | Decided; being written by the slot session, not yet compiled or validated |
| F-D30 | Three columns on Regular and Wide: a collapsible, resizable sidebar (sessions and destinations) in place of the top tab strip, the conversation always in the centre, and a resizable working pane on the right holding the document, artifact, diff or destination in hand, with the conversation bound to its subject. The conversation never narrows under its minimum measure: the pane shrinks, then the sidebar, then the side opened longest ago hides and returns when the window widens. Compact keeps the drawer and a pushed page. Settings stays a full page | Owner, 2026-12-01 | Decided; supersedes the top tabs of F-D26 and closes master plan decision 19. Written on `future` at template `5bf2d987`, never compiled or seen in a window (master plan section 11, layout, 2026-12-01 12:35) |
| F-D31 | One header row for the whole window, amending F-D30's bar and N5's chrome: a single banner of the title bar's height, unfilled on the window material (Mica Alt), in three zones that line up with the three columns. Lead, over the sidebar: the sidebar toggle, the brand mark and one menu button that File, View, Go, Window and Help cascade from (no row of menu titles at any width; macOS keeps its native menu bar). Centre, over the conversation: the project chip and the page's layer (the session header on a session, Settings' section tabs on Settings, nothing on Home). Trail, over the working pane: the pane's layer tabs (Drive, Brain, Governance, Inbox with its unread count, Details) with Back, Forward and Close, then search, the status and update control (always drawn), the pane toggle and the caption buttons. The sidebar has no brand row and the pane no bar of its own; the sidebar, the pane's frame and Settings' ground sit on the material and only the conversation and document bodies are tinted content. A layer tab is `FrameIntent::SelectLayer(key)` (`ui-views/src/frame/layers.rs`). Decided 2026-12-01 by the owner after testing the Windows build of template `df866aed`, which drew three header rows and the menus twice. Validation evidence 2026-12-02 (completion, template `6700890f` code and `ccfdba2c` walk, core `9ffb66d28c`): `/var/www/html/tmpl-chrome/evidence/proof-20261202T053726Z`. Final validation 2026-12-02 (app build template `6f66db68`, pushed `4a49206f`, core pin `d19fba228b`): `/var/www/html/tmpl-chrome/evidence/proof-20261202T115650Z` (walk off-foreground on the left display; on-screen materials stay those of `ccfdba2c`) | | |
| F-D32 | A section's own view takes the centre. Opening the Drive, the Brain, Governance or the Inbox (and a fork's own sections) draws that section in the centre column at the page's measure; a Section / Chat switch at the head of the centre swaps it with the conversation, and in Chat the section's view moves to the working pane and the conversation is bound to the section as a whole (`WorkContext::Section { key, title }`, `members/work/render.rs`) until one thing in it is opened, when it binds to that thing. In Section mode a detail (a document's drawer, a fact, a decision, a notice) opens in the working pane; a Drive document itself opens in the centre. Compact shows the section as the page and pushes details | Owner, 2026-12-02 | Decided; supersedes F-D30's "the conversation is always the centre column". The sidebar, the fit rule, the header row (F-D31) and Settings as a full page stand |
| F-F1 | Independent review: no screen group reaches 8 of 10 on every line | Reviewer, 2026-11-30 | Open |
| F-F2 | Lanes reported gates green that were red (exit codes read through a pipe; a gate with a pipefail race). Gates are now read by their own exit code and the race is fixed | Lead | Fixed in `0f0f9bb5` |
| F-F3 | The theme file is read by every workspace's core pin; moving the theme ahead of the shell's pin broke the shell build on all three systems for one push | Lead | Fixed by the shell pin `d8b634fe`; the theme and every reader's pin must move together |
| F-R1 | Container queries in the console caused layout shift under load and were removed for viewport queries | Console lane W4 | Open; revisit |
