# 05. Native feel

Status: specification, binding from 2026-11-30. Set by the owner after using the desktop harness beside a reference desktop agent app (OpenCode's desktop app, native on Windows) on that day. `03-motion.md`, `04-ux-bar.md` and the experience standard state the same rules; where one of them disagrees with this file, this file holds (decision F-D23).

It applies to every surface that draws a screen: the desktop harness and the phone. The web console is not in its scope.

## 1. The owner's finding

The harness "feels like a toy"; the reference "feels like a proper app". In the owner's words the difference is in hover effects, navigation, icons, fonts, toolbars and layout: the reference has less clutter, a more natural flow, quieter transitions ("ours look like a flying spaceship"), and an integrated, subtle design language (icons without text, for example).

Two things were on screen and both fall short:

| What ran | What it is | Verdict |
|---|---|---|
| The `harness` binary | The GPUI shell lifted from the harness repository. The only build wired to a real instance | Stock toolkit look (blue fills, square controls, system font), real layout bugs (section 5). No design work has gone into it since the lift |
| The `ui-views` examples | The Rune screens of F3. Fixture data only, wired to nothing | Reviewed at 5 to 7 of 10. Over-animated and over-labelled by specification (section 2) |

So there is no build that is both real and good, and the plan until today did not make one its first goal.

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
| N1 | **Still by default** | State changes are instant unless listed in section 4. No shared-element flight, no stagger, no rolling figure, no page slide, no scale on press, nothing that overshoots |
| N2 | **Quiet feedback** | Hover is a background or text colour change within one frame, with no movement and no shadow. Press is a darker tone. Focus is one ring |
| N3 | **Chrome recedes** | One toolbar row. Toolbar and sidebar-foot actions are icons with a tooltip that carries the name and the shortcut; a text label only where an icon alone would be ambiguous (a primary action, a destination list). No key hints drawn inside controls. No absolute paths, ids or raw counts in chrome |
| N4 | **Content first** | The conversation owns the window. Nothing decorates an empty area: an empty list is one muted line, not a centred icon with a heading |
| N5 | **One quiet surface language** | One neutral ground, one raised surface, hairline dividers, one small radius. The accent appears on the one primary action and on focus. The notched corner is the brand mark's and at most one hero surface's (amends F-D10; owner to confirm) |
| N6 | **Type renders properly** | The brand fonts are embedded and are what draws, on every system, with the platform's text rendering. A fallback to an arbitrary system font is a defect. Body 13 to 14 pt on a desktop |
| N7 | **Belongs to its platform** | Native window controls and title-bar behaviour per system; the app's own icon in the taskbar, dock, switcher and tray; the pointer changes shape over text, links, buttons and splitters; native menus and context menus where the system has them; system dark, accent-contrast, reduced-motion and text-scale settings followed |
| N8 | **Popups behave** | A menu, picker or tooltip is anchored to what opened it, stays inside the window, never covers its own opener's context, sizes to its content, and dismisses on outside click and Escape. Rows in a list never overlap, at any font |
| N9 | **Density of a tool** | Compact rows (28 to 32 pt on a desktop), tight consistent spacing, no oversized headings inside the app |
| N10 | **Degrades gracefully** | On a machine without a GPU, a cursor theme or the expected fonts, the app still looks right: software rendering, bundled fonts, a default pointer. It is run on such a machine before every sign-off |
| N11 | **Honest first run** | A first launch can sign in. The default instance works or the first screen says exactly what to enter; an instance without a feature says so in place rather than hiding the destination |
| N13 | **One app, nothing interim** | Nothing has been released, so there is one desktop harness and one mobile app, both drawn by Rune. No second build is kept beside it, the old shell and the Compose app get no fixes, and no placeholder asset, stub screen or half-wired destination is committed as a step on the way: an unfinished destination is absent |
| N12 | **Judged side by side** | A surface is signed only after the owner has used it beside the reference app on the same machine, as a native build of that system (section 6) |

Rules that stay from the UX bar unchanged: U2 where motion exists, U4 instant response, U5 designed states, U6 keyboard reach (bindings exist; they are shown in tooltips, menus and the palette), U7, U9, U10, U11.

## 4. The only motion allowed

Everything not in this table is instant.

| Where | Motion | Limit |
|---|---|---|
| Menu, popover, picker, tooltip, dialog | Opacity fade in and out | 100 ms in, 80 ms out; no translate over 4 pt, no scale |
| Sidebar and details panel open and close | Width change | 150 ms, no bounce; instant under reduced motion |
| Disclosure (a tool row, a folder) | Height change | 120 ms, no bounce |
| Streaming text | Appended as it arrives, the view pinned to the bottom | No per-token animation |
| A running indicator | One small spinner or a slow pulse | One at a time per view |
| Phone: a pushed page, a sheet, the drawer | The platform's own navigation motion, driven by the finger | The system's durations; nothing custom on top |

The kit's motion tokens are exactly these: `overlay_in` (0.10 s), `overlay_out` (0.08 s), `panel` (0.15 s), `disclosure` and `reflow` (0.12 s), with hover and press instant. `scenes` and `stagger` are gone from `theme.json`. A `morph` spring is still declared there because the web console's slower duration alias reads it; no native view reads it.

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
| NF-19 | **Seen on WSL, 2026-11-30 (Rune host, template `759ef4c4`), not closed until the side-by-side:** the host chose the CPU renderer and the window stayed up for 25 s. **On Windows 11 the same day the GPU path drew with letters and icons missing and the CPU path drew whole (the owner's captures), so Windows is pinned to the CPU renderer (template `39d61a74`).** Rune finds no GPU device on WSL and stays on its CPU renderer; how the result looks there is unverified | Rune host | N10 | Host |
| NF-20 | The Rune screens are wired to no instance, so nothing real can be judged in them | Rune host | N12 | Missing |
| NF-21 | **Closed in the views 2026-11-30 (template `a909b3a7`), pending the state sheet.** Sidebar destinations and the session list are text-heavy where the reference uses icons | Rune views | N3 | Design |
| NF-22 | **Rules and audit rewritten 2026-11-30 (template `3fbba54d`, 187 known failures); closes when the expectations are re-recorded and `--states-check` is green.** Tour expectations and 233 known failures predate this file; many assert the motion section 4 removes | Tour, motion audit | N1 | Proof |

Not defects of the product: the "(Ubuntu)" suffix in the window title and the WSL window frame, which are WSLg's. They are the reason for N12's "native build of that system".

## 6. How it is validated, first

Stage **F3-N** in `../stages/f3-desktop-screens.md`. Nothing else in the front-end programme, and no phone screen, proceeds until its gate is signed.

1. **One real window.** The Rune desktop host runs the frame, the conversation, the composer and the model picker against a live instance: sign in, list sessions, send, stream, approve a tool call. Other destinations may be absent.
2. **Native builds.** That window is built and installed as a Windows build on the owner's Windows machine and as a macOS build on a Mac. WSL is used only for N10.
3. **The side-by-side script.** With the reference app open beside it, the owner does the same twelve things in each: launch from the taskbar; resize from 800 to 1600 wide; hover every toolbar and sidebar control; open and close the sidebar; start a session; type and send; watch a reply stream; open the model picker and choose; approve a tool call; open details; switch light and dark; quit and relaunch.
4. **The checks a machine can make.** A tree rule per N1 (no matched ids, no stagger, no roll in any state), N3 (no keycap inside a control, no path in the header), N8 (no overlapping row boxes; every popup inside the window and anchored), N6 (the drawn font family is the embedded one). The motion audit is rewritten to fail on any motion outside section 4.
5. **Sign-off.** A dated line by the owner in the stage file: each of N1 to N12 pass or fail. Every NF row is closed. The GPUI shell is deleted before the gate, not after (N13, F-D24), which closes the rows that are its alone.

## 7. The phone

The same rules, with the platform's own conventions in place of the desktop's: the system's navigation motion and back gesture and nothing custom over them (N1); Material's touch feedback (N2); icons in the top bar and labelled destinations only in the one navigation surface (N3); the system font scale honoured (N6); the launcher icon, the status and navigation bars, the keyboard and the share and picker sheets are the system's (N7). The phone is ported in parallel with the desktop work, on the same kit and views, and the Compose app gets no work: each Compose module is deleted in the commit its Rune replacement lands (N13). The phone has its own side-by-side sign-off, against a native Android app of the owner's choice on a real phone.
