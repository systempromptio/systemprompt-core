# 05. Native feel

Status: specification, binding from 2026-11-30; N1, N2, N5 and section 4 rewritten the same evening around Fluent with a closed list of signature moments (the owner's direction after the GPU path landed). Set by the owner after using the desktop harness beside a reference desktop agent app (OpenCode's desktop app, native on Windows) on that day. `03-motion.md`, `04-ux-bar.md` and the experience standard state the same rules; where one of them disagrees with this file, this file holds (decision F-D23).

It applies to every surface that draws a screen: the desktop harness and the phone. The web console is not in its scope.

## 1. The owner's finding

The harness "feels like a toy"; the reference "feels like a proper app". In the owner's words the difference is in hover effects, navigation, icons, fonts, toolbars and layout: the reference has less clutter, a more natural flow, quieter transitions ("ours look like a flying spaceship"), and an integrated, subtle design language (icons without text, for example).

Two things were on screen and both fall short:

| What ran | What it is | Verdict |
|---|---|---|
| The `harness` binary | The GPUI shell lifted from the harness repository, then the only build wired to a real instance. Deleted on 2026-11-30 (template `798bec04`); the one desktop app is now the Rune host | Stock toolkit look (blue fills, square controls, system font), real layout bugs (section 5). No design work went into it after the lift |
| The `ui-views` examples | The Rune screens of F3. Fixture data only, wired to nothing | Reviewed at 5 to 7 of 10. Over-animated and over-labelled by specification (section 2) |

So there was no build that was both real and good, and the plan until that day did not make one its first goal.

## 2. Why the Rune screens feel wrong: the bar asked for it

The UX bar rewarded spectacle. These lines are the cause, and are withdrawn or rewritten by section 3:

| Line | What it asked for | Effect |
|---|---|---|
| U1 "Nothing teleports. Every change of state travels" | An animation on every state change | Constant movement. Native apps change most state instantly |
| U3 Spatial continuity | Shared-element flights from sidebar row to header, picker row to chip, dock to transcript row; staggered list entrances; rolling counters | The "flying spaceship" |
| U8 Depth and material | Frosted backdrops, the notched corner on every card, dialog and surface | Decoration on every surface instead of a quiet one |
| U6 and the kit's keycaps | A key hint drawn inside buttons and rows | Clutter: "Ctrl N" boxed inside New session |
| "What makes it elite" column of waves 8 to 11 | Flights, rolls, slides and matched zooms per screen group | More of the same, per group |

The independent review of 2026-11-30 judged the screens against that bar and against other products' feature lists. It did not ask whether the app feels native. Its "twenty changes" stand only where they do not conflict with this file; change 4 (the notched corner on every surface) is withdrawn.

## 3. The native bar

N1 to N13 come first: a screen that fails one is not looked at against U1 to U12.

| # | Rule | Pass condition |
|---|---|---|
| N1 | **Fluent motion, nothing else** | Motion follows the Fluent vocabulary of section 4 and only where section 4 lists it: WinUI durations of 83, 167, 250 and 333 ms, decelerate in and accelerate out, nothing that overshoots and no scale on press. Decorative motion is the closed list of section 4.2 and nothing more. Under reduced motion every transition lands at once (rewritten 2026-11-30 by the owner: Fluent-native with signature moments, replacing "still by default") |
| N2 | **Quiet feedback** | Hover is a background or text colour change over 83 ms, with no movement and no shadow. Press is a deeper tone, with no scale. Focus is one ring, drawn only after keyboard input |
| N3 | **Chrome recedes** | One toolbar row. Toolbar, tab-strip and Home actions are icons with a tooltip that carries the name and the shortcut; a text label only where an icon alone would be ambiguous (a primary action, a destination list). No key hints drawn inside controls. No absolute paths, ids or raw counts in chrome |
| N4 | **Content first** | The conversation owns the window. On Regular and Wide, navigation is tabs across the top (Home, one tab per open session), not a sidebar; the phone keeps its drawer (amended 2026-11-30). Nothing decorates an empty area: an empty list is one muted line, not a centred icon with a heading |
| N5 | **Fluent materials** | Mica Alt is the window ground on Windows 11 (22621 and later): chrome (the tab strip, Home's left column) sits directly on it, and the conversation is one layer with a translucent fill the material tints faintly. Every transient surface is Acrylic: flyouts, menus, tooltips, the model picker, the permission request, the palette. Opaque theme ground where the material is unavailable, under reduced transparency, on the CPU renderer and when the window is unfocused. Control radius 4, overlay radius 8 and surface radius 8 (a surface that holds content: the composer, a person's message), continuous corners; Fluent two-layer shadows on flyouts and dialogs; hairline strokes as the surface edge. The accent appears on the one primary action and on focus, and follows the system accent where the theme allows it. The notched corner is the brand mark's alone (rewritten 2026-11-30). **Amended 2026-12-01 (F-D31):** the chrome on the material is the one header row, the sidebar, the working pane's frame and Settings' ground; the conversation and a document's body are the tinted content layers |
| N6 | **Type renders properly** | The brand fonts are embedded and are what draws, on every system, with the platform's text rendering. A fallback to an arbitrary system font is a defect. Body 13 to 14 pt on a desktop |
| N7 | **Belongs to its platform** | Native window controls and title-bar behaviour per system; the app's own icon in the taskbar, dock, switcher and tray; the pointer changes shape over text, links, buttons and splitters; native menus and context menus where the system has them; system dark, accent-contrast, reduced-motion and text-scale settings followed |
| N8 | **Popups behave** | A menu, picker or tooltip is anchored to what opened it, stays inside the window, never covers its own opener's context, sizes to its content, and dismisses on outside click and Escape. Rows in a list never overlap, at any font |
| N9 | **Density of a tool** | Compact rows (28 to 32 pt on a desktop), tight consistent spacing, no oversized headings inside the app. **Amended 2026-12-01 (owner):** a pressable list row that draws a title line and a meta line (Brain fact and proposal, Governance rule and decision, Inbox notice rows) may be up to 68 pt on a pointer; a one-line row stays at 36 |
| N10 | **Degrades gracefully** | On a machine without a GPU, a cursor theme or the expected fonts, the app still looks right: software rendering, bundled fonts, a default pointer. It is run on such a machine before every sign-off |
| N11 | **Honest first run** | A first launch can sign in. The default instance works or the first screen says exactly what to enter; an instance without a feature says so in place rather than hiding the destination |
| N12 | **Judged side by side** | A surface is signed only after the owner has used it beside the reference app on the same machine, as a native build of that system (section 6) |
| N13 | **One app, nothing interim** | Nothing has been released, so there is one desktop harness and one mobile app, both drawn by Rune. No second build is kept beside it, the old shell and the Compose app get no fixes, and no placeholder asset, stub screen or half-wired destination is committed as a step on the way: an unfinished destination is absent |

Rules that stay from the UX bar unchanged: U2 where motion exists, U4 instant response, U5 designed states, U6 keyboard reach (bindings exist; they are shown in tooltips, menus and the palette), U7, U9, U10, U11.

## 4. Motion and materials

Everything not in these tables is instant. Durations are the Fluent set and the kit's motion tokens are exactly these: `fast` 83 ms, `normal` 167 ms, `slow` 250 ms, `emphasis` 333 ms, the curves `decelerate` (in) and `accelerate` (out), and a critically damped `layout` spring. Under reduced motion each lands at once; the tour asserts it.

### 4.1 Fluent motion

| Where | Motion | Limit |
|---|---|---|
| Hover and press | Colour change | `fast`; press a deeper tone; no scale, no shadow |
| Flyout, menu, tooltip, popover | 8 pt rise plus fade | `normal` in (decelerate), `fast` out (accelerate); no overshoot |
| Dialog (the model picker) | Fade plus scale from 0.98 | `slow` in, `fast` out |
| A request that blocks the conversation (the permission request, a question, a notice; F-D29, 2026-12-01) | Not a dialog: it takes the composer's place, a cross-fade in place on `fast` and the height change on `normal` | No scale, no scrim; nothing moves under reduced motion |
| A sign-in step change (the gate; 2026-12-01) | The step's body and actions cross-fade in place on `fast` and the column's height moves on `normal` | No scale, no travel; nothing moves under reduced motion |
| Tab open and close | Width on the `layout` spring; the tabs after a closed one slide in | Critically damped, no bounce |
| Connected animation | A session's title flies from its Home row (or New session's first message) into its tab and the session header (`El::matched`, keyed by session id) | One flight per navigation; `slow`. On the gate the chosen instance flies once from its row into the next step's head, keyed `instance:` (2026-12-01) |
| List entrance (Home lists) | Stagger | First show only, at most 8 items, 20 ms apart, `normal` each |
| A new message | 4 pt rise plus fade, once, when the user's message or a reply's first token lands | `normal`; streaming text has no per-token motion |
| Disclosure (a tool row, a folder) | Height on the `layout` spring | No bounce |
| Scrolling | Edge fade on the transcript and lists, overlay scroll bars, the platform's momentum | Nothing custom |
| A running indicator | The thinking shimmer (4.2) | One per view |
| Phone: a pushed page, a sheet, the drawer | The platform's own navigation motion, driven by the finger | The system's durations; nothing custom on top |

### 4.2 Signature moments (a closed list)

Each is off under reduced motion, reduced transparency, the CPU renderer and battery saver, and the view reads whole without it.

| # | Moment | Where | Limit |
|---|---|---|---|
| S1 | **Thinking shimmer** | A shimmer across the "Thinking" line and the running tool row's label while a run waits | Replaces the pulse; the one running indicator of the view |
| S2 | **Aurora wash** | Surfaces, on the signed-out splash, keyed `ambient-wash`: the instance at the centre and the surfaces it governs (desktop, phone, terminal, web) around it, joined by hairlines, with small marks travelling in as requests and back as decisions, one line after another on a fifteen second round (the marks are the one ambient moment, keyed under `ambient-wash`); the figure is a fixed size and is drawn only at Wide. It replaces the aurora there (2026-12-01, the owner: animation is allowed where it shows the product). The empty session page no longer carries it (2026-12-01, the owner beside the reference app: "less glitter"): its ground is flat and the wordmark sits over one tight, still glow in the accent, keyed `wordmark-halo`, drawn the same on the CPU and GPU renderers | Stops when a run starts; still when off |
| S3 | **Arrival glow** | A permission request, held in the composer's place (F-D29), glows its edge once with the accent; a native toast when the window is unfocused, and a click on it focuses that session | `emphasis`, once |
| S4 | **Drop target** | Files dragged over the window light the composer's edge; a drop attaches them | Steady while the drag is over the window |

Not admitted: light rigs and decorative fills (liquid metal, fire, sparkle). They are showpieces and read as non-native.

### 4.3 Judged side by side

Each surface is judged beside Windows Settings, Windows Terminal, OpenCode and the Claude desktop app, captured at the same size (the walk's reference set, `scripts/harness/walk/reference.ps1`), in light and dark.

## 5. Defect register

Found on 2026-11-30 on a Windows 11 machine running the Linux debug builds through WSL, template `6e9c8e6a`. "Host" defects apply to whichever toolkit draws the window, so they carry over to the Rune host and are checked there too.

| # | Defect | Where | Rule | Kind |
|---|---|---|---|---|
| NF-01 | **Closed 2026-11-30: the shell is deleted (template `798bec04`).** Model picker rows overlap: the name of one row is drawn over the model id of the row above | GPUI shell, composer model picker | N8 | Layout bug |
| NF-02 | **Closed 2026-11-30: the shell is deleted (template `798bec04`).** The model picker opens over the greeting, is not anchored to its button and is cut off at the bottom of the window | GPUI shell | N8 | Layout bug |
| NF-03 | **Seen on WSL, 2026-11-30 (Rune host, template `759ef4c4`), not closed until the side-by-side:** the host wrote its desktop entry and icon at start; the taskbar itself was not looked at, and the Windows build embeds the icon but has not been launched. The taskbar shows a generic icon (a penguin under WSL), not the app's | Host, Linux | N7 | Host |
| NF-04 | No tray or menu-bar item on any system (harness O11 for macOS; never specified for Windows and Linux) | Host | N7 | Missing |
| NF-05 | The pointer never changes shape; the log repeats "Unable to fallback on default cursor icon" | Host, Linux | N7, N10 | Host |
| NF-06 | **Seen on WSL, 2026-11-30 (Rune host, template `759ef4c4`), not closed until the side-by-side:** the host logged "the UI is drawn in the embedded brand family family=Open Sans". Text falls back to whatever the system has ("Ubuntu", "DejaVu Sans"): the shell asks for Segoe UI and embeds no font | GPUI shell | N6, N10 | Host |
| NF-07 | **Closed 2026-11-30: the shell is deleted (template `798bec04`).** Stock blue fills and square controls: the brand theme is not applied to the shipped shell | GPUI shell | N5 | Theme |
| NF-08 | **Closed 2026-11-30: the shell is deleted (template `798bec04`).** Hover gives no or abrupt feedback on rows, toolbar buttons and the composer controls | GPUI shell | N2 | Interaction |
| NF-09 | **Closed in the views 2026-11-30 (template `a909b3a7`), pending the state sheet.** Empty states are a centred icon, a heading and a sentence floating in the sidebar and the main area | Both | N4 | Design |
| NF-10 | **View half done 2026-11-30: a destination the instance does not admit is drawn disabled with its reason (template `954d857e`).** Drive, Brain and Governance are missing with no explanation when the instance admits no extension (the local `full` flavour reports `enabled=0` and has no bridge discovery) | GPUI shell; instance config | N11 | Product |
| NF-11 | **View half done 2026-11-30: sign-in names its refusals (template `2e21ea46`).** First launch points at `https://systemprompt.io`, which has no harness host, and sign-in fails without saying why | Brand default, sign-in | N11 | Product |
| NF-12 | **Closed in the views 2026-11-30 (template `a909b3a7`), pending the state sheet.** Key hints are boxed inside controls ("Ctrl N" in New session) | Rune views | N3 | Design |
| NF-13 | **Closed in the views 2026-11-30 (template `a909b3a7`), pending the state sheet.** The header shows the absolute project path | Rune views | N3 | Design |
| NF-14 | **Closed in the views 2026-11-30 (template `a909b3a7`), pending the state sheet.** An unlabelled "24,630 tokens" in the composer | Rune views | N3 | Design |
| NF-15 | **Closed in the views 2026-11-30 (template `a909b3a7`), pending the state sheet.** Shared-element flights, staggered entrances and rolling figures | Rune views, by specification | N1 | Design |
| NF-16 | **Upstream request R1 (template `extensions/ui/tools/UPSTREAM-REQUESTS.md`).** The text caret is drawn over the placeholder | Rune at the pin (`runtime/selection/caret.rs:274`) | N6 | Upstream |
| NF-17 | **Closed in the views 2026-11-30 (template `a909b3a7`), pending the state sheet.** The details panel holds placeholder copy | Rune views | N4 | Missing |
| NF-18 | **Seen on WSL, 2026-11-30 (Rune host, template `759ef4c4`), not closed until the side-by-side:** Wayland refused, the host took its X11 fallback and the window opened. The Rune window fails to connect over Wayland on WSL ("the display connection failed") and runs only over X11 | Rune host, Linux | N10 | Host |
| NF-19 | **Seen on WSL, 2026-11-30 (Rune host, template `759ef4c4`), not closed until the side-by-side:** the host chose the CPU renderer and the window stayed up for 25 s. **On Windows 11 the same day the GPU path drew with letters and icons missing and the CPU path drew whole (the owner's captures), so Windows was pinned to the CPU renderer (template `39d61a74`).** **Closed on Windows 2026-11-30 (template `84f6eda7`): the cause was NF-35's hand-over bug; with the Rune fork patch (R8) Windows defaults to `auto` again, and the full walk draws every frame whole in light and dark (`captures\84f6eda7`, `84f6eda7-dark`).** Rune finds no GPU device on WSL and stays on its CPU renderer; how the result looks there is unverified | Rune host | N10 | Host |
| NF-20 | The Rune screens are wired to no instance, so nothing real can be judged in them | Rune host | N12 | Missing |
| NF-21 | **Closed in the views 2026-11-30 (template `a909b3a7`), pending the state sheet.** Sidebar destinations and the session list are text-heavy where the reference uses icons | Rune views | N3 | Design |
| NF-22 | **Rules and audit rewritten 2026-11-30 (template `3fbba54d`, 187 known failures); closes when the expectations are re-recorded and `--states-check` is green.** Tour expectations and 233 known failures predate this file; many assert the motion section 4 removes | Tour, motion audit | N1 | Proof |

Not defects of the product: the "(Ubuntu)" suffix in the window title and the WSL window frame, which are WSLg's. They are the reason for N12's "native build of that system".

### 5.1 The first live window on Windows (the owner, 2026-11-30 12:07 to 13:10)

The owner installed the Dev build, signed in to a local instance, started a session and sent a message. His words: "the theming is upsettingly bad", "very blocky", "the model selector is all over the place", "no animation while streaming", "no in-progress animations", "the header of the app is trash, doesn't feel native", "the sidebar looks like a child coded it", "can't see the settings text", "still a long way from native look and feel". Captures: `Screenshot 2026-11-30 125816 copy.png`, `130833.png`, `123758.png`, `120752.png` in the template main checkout. An independent read of the kit, the views and the host against those captures gave the causes below; nothing in the Cause column was run, and the two marked unconfirmed need a capture.

**Every row marked "closed in the views, pending the state sheet" in the table above (NF-09, NF-12 to NF-15, NF-17, NF-21) is reopened: none was ever looked at in the real window.** They close under section 6, item 6.

| # | Defect | Cause | Fix | Owner | Rule |
|---|---|---|---|---|---|
| NF-23 | **Two header rows.** The Windows caption, then a second in-app row with the brand and the session title. The reference draws one integrated toolbar | The host passes no bar (`hosts/desktop/src/main.rs:140`, `platform::window(app, theme, None)`), because the view's `titlebar` (`ui-views/src/frame/titlebar.rs:79-92`) marks no drag region and does not keep clear of the caption insets | `titlebar` becomes the drag region and respects the insets; the host passes `Some(height)`; the tab strip is that one row, with the brand and Home at its leading end. Seen fixed in `captures\b83adf48\10-home\01-home.png`, waits on the owner's read | theming (bar), then harness (flag) | N3, N7 |
| NF-24 | **Nothing moves while a run is in flight.** The header run dot is still; the composer's Stop has no busy cue | The header dot was made still on purpose (template `37e07663`, `frame/header.rs`); section 4 allows exactly one running indicator and the views now draw none that a person sees | One indicator per view that visibly runs: the thinking shimmer (section 4.2, S1) while Busy, and only it | theming | N1, section 4 |
| NF-25 | **Dead air after Send.** Between the user's message and the first assistant part the transcript shows nothing | The waiting pulse (`transcript/message.rs:107-118`) draws only once an assistant message exists | A placeholder reply row from the moment the run is Busy. Seen fixed in `captures\b83adf48\10-home\04-reply-01.png` and `-02`, waits on the owner's read | theming (row), harness (state) | N4, U4 |
| NF-26 | **The reply may not stream on screen** (owner: "no animation while streaming"). The log shows the model stream open and complete; what the window drew during it is unconfirmed | Suspected: `hosts/desktop/src/live/open.rs:128-137` drops a `PartDelta` for a part it does not hold yet, and the session is re-read only when the run goes idle | Create the part from its first delta; an ordering test; then a screen recording of one reply. Seen fixed in `captures\b83adf48\10-home\04-reply-03.png` to `-20`, waits on the owner's read | harness | section 4 |
| NF-27 | **The sidebar foot is a lone green dot.** No account, no instance, no Settings; the owner could not find the settings | The live host passes `instance: None`, `palette: None`, `switcher: None` (`live/view.rs:151-160`) and lists only refused destinations; Settings is not wired | Settings, Notifications and an account and instance menu reachable from Home and the tab strip's trailing end; the sync state carries words. The old foot was seen in `captures\b83adf48\10-home\01-home.png`; waits on the owner's read of the Home page | harness (wiring), theming (Home and tab strip) | N3, N11 |
| NF-28 | **Blocky controls.** Send, Stop, Retry, the model chip: square, outlined boxes beside rounded fields | Controls read `shape control: "sm"` = 4 px (`theme.json`); Secondary buttons add a `border_strong` hairline over a raised fill (`button/mod.rs:249-252`); rows and New session use `md` = 8 px, so controls disagree with each other | One control radius (proposal 6 px) used by every control and row; Secondary is a fill with no outline. Seen fixed in `captures\b83adf48\10-home\01-home.png` and `03-typed.png`, waits on the owner's read | theming | N5 |
| NF-29 | **A focus ring at rest.** The model chip shows a 2 px blue ring on load | The chip is focusable and takes focus at start; the ring is drawn for any focus | The ring shows only after keyboard input. Seen fixed in `captures\b83adf48\10-home\01-home.png`, waits on the owner's read | theming | N2 |
| NF-30 | **The model picker is "all over the place"** (owner). No capture yet | Not found. Anchored with `anchored_fit(opener, Top, Start)` (`pickers/view.rs:246-248`); a mismatched opener key falls back to a centred layer | The picker is a centred modal dialog over a scrim (F-D26), sized to its content, inside the window; a tree rule that the live picker is that dialog. The anchored picker was seen in `captures\55b2aed7\10-home\02-picker.png`; the dialog waits on the owner's read | theming, harness | N8 |
| NF-31 | **The sidebar looks hand-made** (owner: "like a child coded it"). A full-width New session block, a search field with no icon, a selected row with a tint, an accent rule and a blue dot at once | `sidebar/new.rs:20,32`, `sidebar/row.rs:56-66` | On Home: a compact New session control (icon and text), search with an icon, one selection style, one dot colour; in the tab strip, one selected tab style. The sidebar version was seen in `captures\b83adf48\10-home\05-replied.png`; waits on the owner's read | theming | N3, N5, N9 |
| NF-32 | **Roomy and soft.** Bars and rows are taller than a tool's; the session title has no title weight; Open Sans reads larger than the system face | The 44 pt touch minimum is applied on the desktop (`titlebar.rs:84`); tall rows 40; the header title is Body | Desktop rows 28 to 32 pt, the 44 pt minimum on Compact only, a title weight; the owner decides whether Windows draws in the brand face or Segoe UI Variable (decision 18). Seen fixed in every frame of `captures\b83adf48\`, waits on the owner's read | theming | N6, N9 |
| NF-33 | **The conversation sits in a bordered, rounded card inside the window**, like a web page | `frame/window.rs:176-183` | The content area is the window ground; a hairline divides the tab strip from it. Seen fixed in `captures\b83adf48\10-home\01-home.png`, waits on the owner's read | theming | N4, N5 |
| NF-34 | **The sign-in card** has a large dead gap and a full-width brand-coloured button | `ui-views/src/signin` | Size the card to its content; one normal-width primary button. Seen fixed in `captures\55b2aed7\30-signin.fresh\01-signin.png`, waits on the owner's read | theming | N4, N5 |
| NF-35 | **Fixed 2026-11-30 (template `84f6eda7`).** GPU rendering on Windows dropped letters and whole icons after the hand-over from the CPU renderer: Rune's warm frame prepared the new renderer against an empty atlas, which counted as its first upload, so the CPU-placed masks never reached the GPU. GPU from the first frame was always whole (`captures\ce4a669f-gpu-base`); `auto` lost glyphs (`ce4a669f-gpu-auto`) and is whole with the fix (`ce4a669f-fix-auto`) | Rune at the pin, `window/warm_frame.rs` | Upstream request R8 in the template; carried as a dated fork patch (`systempromptio/rune` `d0f056a1`, expires 2027-01-31) until upstream takes it; Windows defaults to `auto` and the overlays and tab strip draw glass | harness | N6, N10 |
| NF-36 | **The window stopped acting after a press**, twice (a probe answered and nothing followed; a typed address never left the window). Not seen in the last four builds; cause unknown | Unknown. A line per effect and event is logged under `HARNESS_LOG=debug` (template `45d0eb22`) | Reproduce with the log on; no sign-off while it is unexplained | harness | N11 |
| NF-37 | **The first session opens in the home directory**, and the engine then walks all of it (seen in the log: cargo checkouts under `C:\Users\ejb50`) | `live/launch.rs`: the project is the saved one or the home directory | No project until one is chosen; the folder dialog (owed list). Seen fixed in `captures\7f7d6d05-after-install.png` and its log, waits on the owner's read | harness | N11 |
| NF-38 | **The installer** shows a progress bar stuck at 1% | One solid-compressed file gives the bar nothing to count | A marquee bar, or no bar | harness | N7 |
| NF-39 | **The proof could not see any of this.** Every row above passed the gates | `ui-tour/native` reads the element tree of fixture hosts on a simulated clock; nothing runs `hosts/desktop` as `main.rs` runs it, nothing captures pixels on Windows, nothing checks radius, outline, density or that something moves while Busy | Section 6, items 6 and 7 below | theming (T5), harness | N12 |

Harness's rows, written 2026-11-30 after the register (template `21fd5bc3`, on `future` at `23d80a3b`). The Windows release build and the installer compile from it and it runs in the installed Dev app; **no test in it has been run and no capture taken, so no row below is closed.**

- **NF-26.** Read against the engine, the suspected cause is not the common path: the engine commits a part before its first delta (`engine/src/run/session/stream.rs`), so a delta for a part not held happens only after a change the window could not place. That case now asks for one read at once instead of at idle, and the session is read once more when the run ends (`live/open.rs`, `read_again`). `live/tests/stream.rs` holds the order (message, part, deltas) and the re-read. A debug line counts the deltas that reach the window (`store changes reach the open session`), so the next reply under `HARNESS_LOG=debug` says whether the text arrived and was not drawn. Still owed: the screen recording.
- **NF-25, host half.** `OpenSession::awaiting_reply()`: the run is going and no text, reasoning or tool part of its reply is held. Nothing draws from it until theming's placeholder row takes it.
- **NF-37.** The project is optional. A launch opens on the directory it names or the one last chosen, never the home directory (earlier builds saved it; it is now ignored). With none, no session list is read, the title bar's switcher reads "No project", and Send or the switcher opens the system's folder dialog (Rune's `native-file-dialog`, `rfd` 0.17.2 added to the UI lockfile); the draft waits. Seen in the log of the installed build: the saved `C:\Users\ejb50` was not listed. The switcher is now drawn in the live bar (`switcher: Some(false)`), which changes what the bar shows; it is theming's to place.
- **NF-38.** The install page's bar takes the marquee style (`harness.nsi`, `MarqueeBar`). The script compiles; nobody has watched an install.
- **NF-39, host half.** `live/tests/window.rs` captures the live view (home, and a session mid-reply) in the tour's runtime and holds it to `ui_tour::native::check`. Two tests are red on purpose until their rows close: `the_host_draws_one_header_row` (NF-23, `live::view::TITLEBAR` is `None`) and `the_sidebar_foot_says_whose_window_this_is` (NF-27).
- **NF-27.** The tour's keyboard seed keeps its instance (`frame_app/seed.rs`), so the five keyboard states draw the foot; their expectations need re-recording. The live wiring waits for theming's foot.
- **NF-36.** Not reproduced. One lead, unverified: mobile reports the pixels "one state behind after a change that draws a single frame" on the emulator while the tree is right (master plan section 11). The same fault on the CPU renderer would look like a press that did nothing until the next input.
- **Capture `7f7d6d05-home.png`** (`C:\Users\ejb50\harness-evidence\captures`, the installed Dev build at template `7f7d6d05`, signed in, home page, taken by the harness session with the owner's leave; not yet read by the owner, so nothing closes). It shows: one header row with the system's caption buttons over the view's bar and the brand in it (NF-23); the foot with Settings, the instance control and "Synced just now" in words (NF-27; Settings is listed and disabled, the window has no settings page); the caret in the composer's input and no ring on the model chip (NF-29); the search field with its magnifier and a compact New session row (NF-31); no card round the content (NF-33). Not shown, because nothing was pressed: a reply streaming (NF-24, 25, 26), the model picker (NF-30), sign-in (NF-34).
- **Capture `7f7d6d05-after-install.png`** (the owner reinstalled from the new installer, chose `Downloads` in the folder dialog and sent "hello"): the project name and the session title in the one bar, the user's message and the reply drawn, the model named on the chip. The log beside it: `ChooseProject` left the window, the session was created in `C:\Users\ejb50\Downloads` and not the home directory (NF-37), and the store changes reached the window as they were committed, one of them a delta, each drawn (NF-26: the text arrives; a longer reply is still owed a recording). The owner's judgement of this build: "still pretty awful", and the face is wrong (decision 18, now decided: the system face).
- **Host halves wired at `7f7d6d05`:** the bar's height and caption insets (NF-23), `TranscriptState.busy` from Send to the run's end (NF-25), the instance and a disabled Settings row (NF-27), focus to the input at start and on a new session (NF-29), the search icon (NF-31).
- **NF-30, NF-35.** Unchanged: the flag waits for theming's bar, the picker waits for a capture, and R6 is theming's file.
- **The scripted walk, template `b83adf48` (2026-11-30).** `scripts/harness/walk/walk.sh` builds the commit on the Windows checkout, signs a copy of the app in on its own data root (`harness --data-root`, no single instance, no tray) and drives the real window with no person in it: pointer presses posted to that one window, typed keys and part positions through `harness --drive` (`live/drive.rs`), frames by PrintWindow of that process only. Frames and `sheet.png` are in `C:\Users\ejb50\harness-evidence\captures\b83adf48\`; three segments (`10-home`, `20-approvals`, `30-signin.fresh`) pass. Everything below is "seen fixed by harness" with its frame; nothing is closed until the owner has read the sheet.
  - NF-23 one header row with the caption buttons over it: `10-home/01-home.png`. NF-33 no card round the content: the same frame.
  - NF-25 a "Working" row stands from Send: `10-home/04-reply-01.png`, `-02`. NF-26 the reply arrives in frames: `04-reply-03` to `-20`, about 0.37 s apart, each with more text than the last. NF-24 the header dot beside the title is the one thing that changes during the run (pale in `04-reply-08`, full in `20-approvals/02-approval.png`); stills cannot show its rhythm.
  - NF-27 the foot: Settings (listed, disabled), the shield and "Synced just now": `01-home`. Settings itself is still owed.
  - NF-28, NF-29 one radius, no outlines, no ring at rest; Send disabled and enabled: `01-home`, `03-typed`.
  - NF-30 the picker opens over the composer from its chip, inside the window: `10-home/02-picker.png`. Left to judge: the list is cut at eight rows with nothing saying it scrolls.
  - NF-31 search with its icon, a compact New session row, one selection style, titles from the engine ("TCP congestion control explanation"): `05-replied`. **New, found by the walk:** the day label's fill stands about 6 px past the sidebar's trailing edge over the hairline (`sidebar/section.rs`, the sticky header), visible beside "Today" in `05-replied`.
  - NF-32 the face is Segoe UI Variable (the host's first-frame check logs it) at tool density: every frame.
  - NF-34 the sign-in card from a fresh data root: `30-signin.fresh/01-signin.png`, narrow in `02-signin-narrow.png`.
  - Approvals: the card, Approve and Deny, and the denied row: `20-approvals/02-approval.png` to `05-denied.png`. *Note, 2026-12-01: F-D29 supersedes the card's placement; the request takes the composer's place and the transcript keeps a waiting marker and the record. The walk above is kept as the record.*
  - Width 800 and 1600: `10-home/08-narrow.png`, `09-wide.png`.
- **NF-36, from the walk.** Every pointer press is compared with the frame before it; a press that changes nothing within a second is recorded. Over four full walks, every press on a control changed the window within 100 ms. Two no-effect presses were seen early and traced to the rig (its own pointer move landed between a press's down and up); none since that was fixed. Each press that reaches the host is now logged by its kind (`live/intents.rs`). Not reproduced; the row stays open.
- **Found and fixed by the walk:** the model a person chose was dropped at every launch, because the empty model list that arrives before the first sync was read as "no longer offered" (`live/reduce.rs`, template `3fb44ae1`); `20-approvals/01-restored.png` shows the chip on the model chosen in the segment before.
- **Rune at the pin, for upstream:** `--window-script` never starts on the CPU renderer (its clock starts only in the GPU draw path, `window/host/draw.rs`), which is why the walk drives the window itself; a window off the desktop is never presented, and one covered by other windows stops live drawing unless the pointer reaches it.
- **NF-35 captured for upstream** (`captures\b83adf48-gpu\10-home\`, the same walk with `HARNESS_RENDERER=auto`): once Rune hands the window to the GPU, letters are missing all through Segoe UI Variable text (the title reads "TCP c ng ti n c t ol expla ati"), the wordmark is gone and the composer's placeholder is mostly blank; bold runs survive. The CPU renderer draws all of it (`captures\b83adf48`), so Windows stays pinned to it. The fault did not change with the system face.
- **Dark** (`captures\b83adf48-dark\10-home\`, `--theme dark`): the same nine states pass; `05-replied.png` and `02-picker.png` read as the light ones do.
- **NF-38 not verifiable by the walk:** a silent install draws no page, and pressing through a visible one means input to a window that is not the harness and an install over the owner's. It stays for the owner's eye at the next install.
- **Latest sheet:** `captures\55b2aed7\sheet.png` (template `55b2aed7`): the same 39 frames, all three segments pass, no press without effect. Theming's three fixes are seen in it: the day label ends at the sidebar's edge (`10-home/05-replied.png`), the picker stands above the composer in whole rows with a fade at its cut edge (`02-picker.png`), the approval card has one label and its three actions on one row with no empty band (`20-approvals/02-approval.png`), and sign-in sits just above the middle (`30-signin.fresh/01-signin.png`). The sidebar's running dot is gone from the finished session in `05-replied.png` in this walk and the one before, about 1.4 s after the run ends; the stale dot theming read in `b83adf48` was not seen again.
- **Not yet run:** `--tour live`.
- **The walk at template `02c8c346`, 2026-12-01 08:33** (`captures\02c8c346\`, light, CPU renderer, 57 frames, `sheet.png`; 8 of 10 segments pass, see the F3-N stage file). The frame to read for each row; **none is closed, each waits on the owner's read**:
  - NF-23, NF-33 (one bar, no card): `10-home/01-home.png`, `06-home-page.png`, `06b-tab.png`.
  - NF-24, NF-25, NF-26 (something runs, no dead air, the reply streams): `10-home/04-reply-00.png` to `04-reply-23.png`, then `05-replied.png`.
  - NF-27 (account, instance, Settings reachable): `10-home/06-home-page.png`; the account path in `95-account.own/01-palette-sign-out.png` and `02-gate.png`. Settings itself has no frame: `40-settings` failed at its first press.
  - NF-28, NF-29 (one radius, no outline, no ring at rest): `10-home/01-home.png`, `03-typed.png`, `20-approvals/02-approval.png`.
  - NF-30 (the picker as a centred dialog): `10-home/02-picker.png`.
  - NF-31 (Home's list, one selection style): `10-home/06-home-page.png`, `07-new-session.png`.
  - NF-32 (density and face): every frame; `08-narrow.png` and `09-wide.png` for the widths.
  - NF-34 (the gate): `30-signin.fresh/01-signin.png`, `02-signin-narrow.png`, `95-account.own/02-gate.png`.
  - NF-36: no press without effect was recorded in the eight passing segments. NF-37, NF-38: not in this walk.
  - The palette (run 3): `90-chrome/02-palette-chord.png`. Approvals: `20-approvals/02-approval.png` to `05-denied.png`.
  - No frame exists yet for Settings, Notifications, Brain, Governance or Drive, nor for any of NF-40 to NF-48 under theming's fixes of today (this head carries them from `1a9f4433` only after the merge that followed the walk).

Fixed the same day, in the host, and seen fixed by the owner or in the log: a console window beside the app (template `405dfedb`); an installer that started nothing (`d7096f1e`); a default address a passkey cannot use (`c4438f2b`); no models after sign-in, because the sync never applied the instance to governance (`02b2f9ab`).

### 5.2 Materials on the live window (spike, 2026-11-30)

A throwaway host flag (`HARNESS_MATERIAL`, template `f7d2a515`) drew the Windows 11 window transparent over each system backdrop and asked for the system's per-element Acrylic (`El::system_material(Popover)`, Rune feature `windows-system-material`) on the picker. Walked with `--on-screen` (the window raised and read from the screen) and once in the background (PrintWindow). Captures in `C:\Users\ejb50\harness-evidence\captures\`: `ede71f9e-spike-micaalt`, `-spike-acrylic`, `-spike-none`, and `f7d2a515-micaalt-bg`.

- **The window material draws.** Mica Alt tints the ground with the wallpaper (`spike-micaalt/01-home.png`); Acrylic blurs the desktop behind the whole window (`spike-acrylic/02-picker.png`). Mica Alt is the ground.
- **Per-element Acrylic does not draw.** Over Mica Alt and Acrylic the picker shows the page behind it sharp, with no blur (`spike-micaalt/02-picker.png`). Transient surfaces therefore take Rune's in-window `backdrop_blur` over the Mica ground, which frosts properly (`spike-none/02-picker.png`). Filed as R9 in the template's `docs/ui/UPSTREAM-REQUESTS.md`.
- **No opaque flash from the CPU-first start:** Rune opens a transparent window on the GPU on Windows whatever `CpuFirst` says, so a window with a material never starts on the CPU renderer.
- **PrintWindow does not see DWM materials:** the background capture shows a flat light grey ground (`f7d2a515-micaalt-bg/10-home/01-home.png`). Frames that judge a material are taken `--on-screen`.
- **Unfocused:** Windows draws its own flat fallback while the window is not the foreground window; the view follows it with the opaque theme ground (N5).

### 5.3 Read of the Fluent walk (theming, 2026-12-01)

Theming read the frames of the scripted walk at template `8f9aae69` in light and dark (`C:\Users\ejb50\harness-evidence\captures\8f9aae69-fluent\`, `8f9aae69-fluent-dark\`). The walk passed; these are defects a person sees in its frames. State, 2026-12-01 08:30: the fixes are written and type-check on `future` (template `1a9f4433`); none has been seen in a window, so none is closed.

| # | Defect | Frame | Fix | Owner | Rule | State |
|---|---|---|---|---|---|---|
| NF-40 | No reading column: transcript lines and the composer run the window's width, about 200 characters a line | `8f9aae69-fluent\10-home\04-reply-10.png`, `05-replied.png` | One centred column from a timeline width (focused, comfortable, wide; `06-layout-and-appearance.md`) | theming | N4, N9 | Written at `11ddb887`, waits on a capture |
| NF-41 | The aurora reads as vertical curtains, as fire in dark, salmon under the picker's scrim, and its rectangle shows at 1600 wide | `01-home.png` in both schemes, `02-picker.png`, `09-wide.png` | A low unstructured wash, a strength per scheme, feathered edges, absent under a scrim | theming | N1, section 4.2 | Written at `ce6fffe2`. On the empty session page the wash is removed on `s/polish` (2026-12-01): on the CPU renderer its two page-wide gradients drew as crossing rings, about eleven 8-bit steps over 450 pt with no dither. The splash keeps its wash and still waits on a capture. Read 2026-12-01 from the owner's capture `Screenshot 2026-12-01 130645.png` (still wash): the brand panel holds 30 to 42 flat tones in bands up to 164 px wide. The splash's still ground becomes a tight glow under grain and its moment becomes Surfaces (S2) |
| NF-42 | In dark the shimmer is a solid pale block over the session title | `8f9aae69-fluent-dark\10-home\04-reply-03.png` | A highlight over the glyphs only | theming | N1 | Written at `ce6fffe2`; the glyph mask is the compositor's (request 3); waits on a capture |
| NF-43 | The session header is a pale strip with a second running dot; three dot languages in one window | `04-reply-10.png` | The title on the ground with a hairline, the shimmer as the one indicator | theming | N3, N5 | Written at `11ddb887`; the host's strip lost its fill and took a hairline on `s/polish` (2026-12-01); waits on a capture |
| NF-44 | The user's message has almost no fill in light and a heavy bubble in dark | `05-replied.png` in both schemes | One fill role, the same step in both schemes | theming | N5 | Written at `11ddb887`, waits on a capture |
| NF-45 | The picker groups by protocol, the page reads through its Acrylic, the list is cut with no sign that it scrolls, and the close control is a white square | `02-picker.png` | Groups by provider, a denser tint, an edge fade, the quiet icon button | theming | N5, N8 | Written at `d1366be8` and `1a9f4433`, waits on a capture |
| NF-46 | The arrival glow is a wide halo still standing after the request arrived | `20-approvals\02-approval.png`, `04-second-approval.png` | A tight accent edge, once, gone after `emphasis` | theming, harness for the compositor | section 4.2 | Written at `ce6fffe2`; the glow's core is the compositor's (request 3); waits on a capture. 2026-12-01: F-D29 moves the request into the composer's place; the glow is read there once recaptured |
| NF-47 | Home: New session is bare text at the far edge, Notifications reads as disabled, the selected row is brown | `10-home\06-home-page.png` | A real button; one selection tone | harness (it holds `home/**` in run 3), theming for the tone | N3, N5 | Harness's; no theming commit yet for the tone |
| NF-48 | The composer's 2 px edge and the square bordered Send read heavy | `01-home.png` | A hairline edge; the kit's icon button | theming | N5 | Written at `11ddb887`, waits on a capture |
| NF-49 | A text field has no edge at rest: its fill is the ground's (`bg_base`) and its only edge is the input shadow, 1.03:1 against the page in the owner's capture | `Screenshot 2026-12-01 130645.png` | The kit's field draws its own shell: a raised fill, a hairline edge that reaches 3:1 with a heavier bottom edge, the focus colour on the bottom edge while focused; a test holds the edge to 3:1 on every surface | sign-in session (kit) | N5 | Open, 2026-12-01 |
| NF-50 | The gate's step heading is the smallest heading on the page, its actions span the column although `steps.rs` says an action is as wide as its label at Regular, the saved instances are bare text inset from the field, and Return does nothing a control declares | same capture | One page-title role for a page, a dialog and a gate step; actions fit their label and sit at the trailing edge; rows carry a leading tile and align to the field; Continue is the default button | sign-in session | N3, N9 | Open, 2026-12-01 |
| NF-51 | On the desktop an instance that needs a newer app shows the generic problem step ("Update needed", Try again) and never the below-minimum step with both versions and the update (`hosts/desktop/src/live/gate.rs` maps it to `Problem(Incompatible)`) | `Screenshot 2026-12-01 131639.png` | The gate maps it to `BelowMinimum`; the step names the instance, both versions and the update. The floor and the offer come from the updater work in core's device crate, which another session holds | sign-in session for the view, the updater's session for core and the host mapping | N11 | Open, 2026-12-01 |

## 6. How it is validated, first

Stage **F3-N** in `../stages/f3-desktop-screens.md`. Nothing else in the front-end programme, and no phone screen, proceeds until its gate is signed.

1. **One real window.** The Rune desktop host runs the frame, the conversation, the composer and the model picker against a live instance: sign in, list sessions, send, stream, approve a tool call. Other destinations may be absent.
2. **Native builds.** That window is built and installed as a Windows build on the owner's Windows machine and as a macOS build on a Mac. WSL is used only for N10.
3. **The side-by-side script.** With the reference app open beside it, the owner does the same fourteen things in each: launch from the taskbar; resize from 800 to 1600 wide; hover every tab-strip and Home control; open Home and return to a tab; open and close a tab; start a session; type and send; watch a reply stream; open the model picker and choose; approve a tool call; open details; switch light and dark and one colour theme; switch top tabs and side tabs; quit and relaunch.
4. **The checks a machine can make.** A tree rule per N1 (motion only where section 4 lists it: a flight only on the connected animation's session keys, a stagger of at most 8 siblings 20 ms apart, no roll; every duration within the token set; everything lands at once under reduced motion), N3 (no keycap inside a control, no path in the header), N8 (no overlapping row boxes; every popup inside the window and anchored), N6 (the drawn font family is the embedded one). The motion audit fails on any motion outside section 4, and on any signature moment of 4.2 that keeps running under reduced motion, reduced transparency or the CPU renderer.
5. **Sign-off.** A dated line by the owner in the stage file: each of N1 to N13 pass or fail. Every NF row is closed. The GPUI shell was deleted before the gate (2026-11-30, template `798bec04`; N13, F-D24), which closed the rows that were its alone.

6. **Seen in the real window.** No NF row closes on a tree test, a fixture or a render in the container. A row closes when a capture of the installed Windows build, signed in to an instance, shows it fixed and a person has read the capture. The capture's file name goes in the row.
7. **Checks the gates lacked** (NF-39): the live host is launched as `main.rs` launches it, in the pinned image, and its tree is held to the same rules as the fixtures; a rule that exactly one element loops while a run is Busy and none when idle; a lint that every control reads the one control radius and that no Secondary button draws an outline; a metrics rule for row and bar heights by size class; a pixel capture of the installed Windows build attached to every milestone report.

## 7. The phone

The same rules, with the platform's own conventions in place of the desktop's: the system's navigation motion and back gesture and nothing custom over them (N1); Material's touch feedback (N2); icons in the top bar and labelled destinations only in the one navigation surface (N3); the system font scale honoured (N6); the launcher icon, the status and navigation bars, the keyboard and the share and picker sheets are the system's (N7). The phone is ported in parallel with the desktop work, on the same kit and views, and the Compose app gets no work: each Compose module is deleted in the commit its Rune replacement lands (N13). The phone has its own side-by-side sign-off, against a native Android app of the owner's choice on a real phone.

### 7.1 Phone motion profile

The phone's row of section 4, made exact. Rich within the bar: the finger drives every movement, nothing overshoots, and there is no shared-element flight, no stagger and no scale (no recede scale under the drawer, no press scale). Feedback is a tone change. Each value is a `Motion` field in `ui-theme` (`fixed.rs`, native only; the theme's springs stay the web console's) and reaches a view only through `ui-components::motion`.

| Token | Value | Where it is used |
|---|---|---|
| `nav` | spring, 0.35 s, no bounce | A pushed page at Compact slides in from the trailing edge over the page it covers and out again on pop (`motion::push`, `motion::nav`); the edge back drag moves it with the finger |
| `drawer` | spring, 0.28 s, no bounce | The drawer's edge and the page under it (`motion::drawer`), settling after a toggle or a release |
| `sheet` | spring, 0.40 s, no bounce | A bottom sheet's travel (`motion::sheet`) |
| `keyboard` | 0.25 s, overridden by the host | A docked bottom (composer, sign-in actions) follows the keyboard on the duration and curve the host reports (`PhoneState::set_keyboard_motion`, `view::keyboard_lift`) |
| `release_lookahead` | 0.15 s | A released drag settles where it would be this long after at the finger's velocity, read from its last two clocked samples (`motion::Flick`); past halfway completes |
| `drift` | 0.3 of the travel | The covered page drifts toward the leading side under a push, and toward the trailing side under the drawer (`motion::drift_offset`) |
| `dim_falloff` | 1.3 | The scrim over a covered page has opacity `scrim.a * progress^1.3` (`motion::dim`, `motion::dim_level`), drawn with the brand's `phone-scrim` |

Hover and press stay instant: a row, chip or button takes the press tone within one frame. Under reduced motion every row above lands at once. At Regular a pushed page sits beside its list and does not slide.

