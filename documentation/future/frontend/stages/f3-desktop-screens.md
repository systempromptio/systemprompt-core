# F3. Desktop screens

**Goal.** Every desktop tour state is drawn by Rune, meets the UX bar U1 to U12 ([`../architecture/04-ux-bar.md`](../architecture/04-ux-bar.md)) and is proven headlessly; then gpui is deleted.

**Entry.** F2 closed (locally on 2026-11-29; hosted proof running).

**Specification.** `../architecture/02-rune-integration.md`; `../architecture/03-motion.md` section 6; `../testing/02-headless.md`; the tour list `extensions/harness/tests/tour/states.txt` (58 rows, 30 manual today).

Programme waves 7 to 12. At most four lanes open and two compiling, `CARGO_BUILD_JOBS=3`, one target directory per lane deleted at hand-off; the wave gate runs on the merged tree before the push. The terminal and preview (rows 23, 24) and parallel sessions (22) land with harness S5 wave D, on these components.

## Stage F3-N: native feel, first (opened 2026-11-30)

**Everything below this section is paused until this gate is signed.** Specification: [`../architecture/05-native-feel.md`](../architecture/05-native-feel.md). No more than three lanes; none adds a screen.

| Lane | Repo | Work |
|---|---|---|
| **N-A One real window** | template, core | The Rune desktop host runs frame, conversation, composer and model picker against a live instance (sign-in, sessions, send, stream, approve). Needs core lane F3-C3 only where the views still import the engine. Closes NF-20 |
| **N-B Quiet kit** | template | `ui-components` and `ui-views`: remove flights, staggers, rolls, press scale and page slides (N1); hover and press as colour only (N2); icon buttons with tooltips carrying name and shortcut, key hints out of controls (N3); one surface language and radius, notch on the brand mark only (N5); muted one-line empty states (N4); popups anchored and contained (N8); compact rows (N9). Closes NF-09, NF-12 to NF-15, NF-17, NF-21 |
| **N-C Native host** | template | App icon on the window, taskbar and tray on Windows, macOS and Linux; a tray or menu-bar item; pointer shapes with a bundled fallback; embedded fonts verified as the drawn family; Wayland and software-rendering paths; native window controls; Windows and macOS installers of the Rune host. Closes NF-03 to NF-06, NF-18, NF-19 |
| **N-D Proof rewritten** | template | Tree rules for N1, N3, N6, N8; the motion audit fails on motion outside the allowed table; tour expectations re-recorded once N-B lands; the 233 known failures re-triaged against the new bar. Closes NF-22 |
| **N-E First run** | template, core | The default instance and the sign-in gate (NF-11); an instance that admits no extension says so in place (NF-10); the local flavours enable bridge discovery |

The GPUI shell gets no work and is deleted inside this stage, as soon as the Rune window covers sign-in, sessions, send, stream, approve and the picker (N13, F-D24; was wave 12). That closes NF-01, NF-02, NF-07 and NF-08. There is one `harness` binary and one installer.

State, 2026-11-30: N-B is split into the theming session's lanes T1 to T4. T1 (kit motion: overlays fade only, one panel curve, hover and press in one frame) landed at template `50dd2c64`; T2 to T4 and N-D (T5) are in progress and uncompiled until milestone 1.

The three sessions executing this stage and their path ownership are in the template checkout: `harness.md` (N-A, N-C, N-E, the deletion, core lane F3-C3), `theming.md` (N-B, N-D), `mobile.md` (the phone on the same kit).

**Gate.** Section 6 of the specification: the side-by-side script on native Windows and macOS builds, the machine checks green, every NF row closed or assigned to the deletion, and the owner's dated line below.

| Date | N1 to N12 | Signed |
|---|---|---|
| | | |

## Wave 7: the bar as machinery, and the frame

| Lane | Repo | Work |
|---|---|---|
| F3-A1 Frame views (resumed) | template | `ui-views/src/frame/**`: title bar, sidebar, session header, frame; core harness dependency in the UI workspace; `core-pin.sh --ui` |
| F3-A2 State tour (resumed) | template | `crates/ui-tour` shared by gallery and host; desktop state registry, runner, `tour.sh --states-*`, `PORTED.tsv` ledger gate, reduced-motion and compact columns |
| UX-K Kit motion and missing parts | template | `ui-components`: overlay enter and exit on `overlay` for dialog, menu, popover, tooltip, select; disclosure and reflow for diff fold, code wrap, list rows; `press_scale` on pressables; a notched-corner `Surface` built on `Shape` paths; toast queue with timeout and undo; command palette on `Combobox`; skeleton shapes per row kind; split pane wrapper; size-class helper; frosted overlay backdrop with the reduced-transparency fallback. Each with stories and `motion_gate` tests |
| UX-G Gates and audit tool | template | `extensions/ui/tools/motion-audit`: runs scripted flows, records `MotionTrace` and frame statistics, scores U1, U2, U4; `budgets.json` that only tightens; new rule kinds for U7 and U9 in `ui-tour`; intent-coverage and state-completeness gates with self-tests; all wired into `gates=(` and `ui.yml`. Measures the (m) numbers on the hosted runner and freezes them |
| F3-C0 Core models | core | size class, window restore, the three `From` impls in `members::brain`; theme: reconcile the web's overshooting easings with the native springs; elevation and shape tokens the kit needs |
| F1a-B6 Compose tokens (resumed) | template | as planned |

F3-A1 also takes a `compact` flag from a size-class value and uses matched ids for the sidebar-to-header flight. F3-A2 builds `crates/ui-tour` with the reduced-motion column (the runtime has `set_system_reduced_motion`) and the state-completeness ledger. Owned paths: F3-A1 `extensions/ui/crates/ui-views/src/frame/**`; F3-A2 `extensions/ui/crates/ui-tour/**` and `extensions/ui/hosts/desktop/tour/frame/**`; UX-K `extensions/ui/crates/ui-components/**`; UX-G `extensions/ui/tools/motion-audit/**` and the new `scripts/check-*.sh`.

Then F3-A2 phase 2: frame states (tour rows 04, 27 to 29, 39, 40) with loading, empty, error and offline rows, the sidebar-to-header flight, keyboard-only flows.

**Gate.** U1 to U11 green for the frame group in the pinned image, hosted; UX-G has measured and frozen the (m) numbers in `budgets.json`; the broken fixtures (a popped overlay, a 60 pt row, an unbound intent, a screen with no loading state) each fail their gate; contact sheet and clips on the status page; owner sign-off (U12).

## Waves 8 to 11: one screen group per wave, three lanes each

Each wave has a Views lane (`ui-views/src/<group>/**`), a States and flows lane (`hosts/desktop/tour/<group>/**`: every old tour row, the missing states for U5, scripted keyboard flows, audit scripts) and one web console lane in parallel.

| Wave | Desktop group | What makes it elite (beyond porting) | Web console lane |
|---|---|---|---|
| 8 | Transcript and composer | Streamed text reveals on `reflow` with bottom anchoring and no row jump; tool rows expand in place; approval moves from dock into its transcript row as one flight; virtual rows for long sessions; composer attachments animate in; token and cost counters roll | W1: checks on every template (design language, density at four widths, axe light and dark), duration lint |
| 9 | Docks and pickers | Docks rise on `overlay` and resolve into the transcript; pickers are the command palette with scoped lists; search is instant with fuzzy ranking; one-key approvals; focus returns to the composer | W2: command palette and shortcut sheet; skeletons shown on every list and detail |
| 10 | Settings, sign-in, governance, notifications | Sign-in is one continuous flow with a matched brand mark; pages change by push and slide with shared headers; every refusal says cause and next step; sync state is a live line, not a page | W3: view transitions list to detail; optimistic updates with undo |
| 11 | Drive and Brain | Folder tree with disclosure motion; document preview as a matched zoom; sync progress as rolling figures; memory proposals accept and reject with haptic-ready intents | W4: container queries and anchor positioning replace the scattered breakpoints; phone and tablet layouts |

Tour rows per group: transcript and composer 5 to 7, 11, 17, 30, 33, 36, 41 to 43, 46; docks and pickers 8, 9, 12, 31, 32, 35, 38; settings group 1 to 3, 13 to 15, 19 to 21; Drive and Brain 16, 25, 26. Rows found in no group go to the nearest wave in its brief.

**Gate per wave.** The group's rows in the old tour marked ported; U1 to U11 green for the group; the console lane's checks green in e2e (`just e2e --project chromium`); owner sign-off on the sheet and clips.

## Wave 12: F3-Z, serial

The deletion lane's timing is agreed with the harness session before the wave opens (F-O6).

| Lane | Owned paths | Work |
|---|---|---|
| **F3-Z1 Motion audit** | `extensions/ui/tools/motion-audit/**` | Whole-app audit over every transition in `../architecture/03-motion.md` |
| **F3-Z2 Reduced-motion matrix and cross-group flows** | `extensions/ui/hosts/desktop/tour/reduced/**`, `tour/flows/**` | Every state under reduced motion; first run to first answer; approve, deny, retry; offline and back |
| **F3-Z3 Deletion** | `extensions/harness/{views,shell,shared,theme}/**`; `deny.toml`; `extensions/harness/Cargo.toml` | Delete the GPUI crates and every gpui dependency; drop the nine toolkit advisories; G6 hard for gpui; installer and Harness workflow build the Rune host |

**Gate.** `grep -r gpui` finds nothing outside history; `cargo deny` passes without the nine advisories; the installer starts the Rune host on Windows (harness session's evidence run).

## Stage gate (L2)

- G1 to G10 and U1 to U11 over every desktop state: light and dark, both brands, regular and compact, reduced motion.
- The S2 suites, unchanged.

## Exit criteria

1. Stage gate green at one commit.
2. `rg gpui extensions/ Cargo.lock` returns nothing.
3. No tour state is manual except one only a pointer or a menu held by a person reaches; each has its reason.
4. Each wave has the owner's dated U12 sign-off line below, every rubric line at 8 or more.

## Sign-off (U12)

| Wave | Date | Scores | Signed |
|---|---|---|---|
| 7 | | | |
| 8 | | | |
| 9 | | | |
| 10 | | | |
| 11 | | | |

## Debt removed

105 view files importing the toolkit directly; the nine toolkit advisories in `deny.toml`; the tour's manual states; the design note saying views name toolkit types only through `shared`.

## Decisions reserved to people

- U12 per wave; GPUI deletion timing (F-O6).
