# 01. The theme source

Status: specification draft. Types below are shape, not final signatures; F1a wave A fixes them in core as harness sub-stage S5-C2a.

## 1. What exists today

Measured in the template's `future` worktree on 2026-11-29.

| Source | Where | What it holds |
|---|---|---|
| Palette generator | `extensions/harness/theme/tools/systemprompt_palette.py` (396 lines) | Reads the web CSS and writes the desktop palette: the wrong direction |
| Desktop palettes | `extensions/harness/theme/src/palettes/{systemprompt,graphite}.rs` | Two themes compiled in; `graphite` is hand-typed Rust with no source file and one brand |
| Desktop tokens and contrast | `extensions/harness/theme/src/{tokens,scale,color,highlight,toolkit_colors}.rs` | Scale, highlight colours, `contrast_ratio`, `AA_TEXT`, `AA_LARGE` in `color.rs`; mapping onto the toolkit in `toolkit_colors.rs` |
| Desktop motion | `extensions/harness/shared/src/motion.rs` (92 lines) | `FAST` 120 ms, `NORMAL` 180 ms, `PULSE` 1600 ms, `SLIDE_DISTANCE` 6 px; `reduced(cx)` |
| Admin CSS tokens | `storage/files/css/admin/01-tokens-{avatar,data,layout,primitives,scale,semantic,shadow,surface}.css` | Light only |
| Public-site CSS tokens | `storage/files/css/core/{tokens,tokens-primitives,variables,page-tokens}.css` | Hand-typed HSL in `variables.css` and `tokens.css` |
| Web theme config | `services/web/config/theme.yaml` | `themeColor: "#f79938"` (orange); fonts OpenSans (body) and Inter (heading) |
| Android | `extensions/mobile/android/design/` (Kotlin, 2,284 lines), `ColourTokens.kt`, `ColourTokensTest.kt`, `app/src/main/res/values{,-night}/colors.xml` | Hand-copied colours and a third contrast check |
| iOS | `extensions/mobile/ios/Design/BrandPalette.swift`, `ios/Tests/BrandPaletteTests.swift` | A placeholder palette |

Web CSS under `storage/files/css/` holds 1,105 `px` literals.

## 2. The declaration

One file per brand, `extensions/ui/themes/<brand>/theme.json`, authored in OKLCH and validated against `themes/theme.schema.json`, which is generated from the core types by `schemars`.

| Group | Contents | Feeds |
|---|---|---|
| `ramps` | Hue, chroma and lightness steps per ramp (accent, neutral, status hues) | References from roles |
| `schemes.light` / `.dark` | Roles: surface, text, icon, border, interaction, accent, control, status (success, warning, danger, info), diff, syntax, selection, scrollbar | `Kit.c` and state colours; `ui_theme::{DiffColors, SyntaxColors}`; `--sp-*` CSS |
| `type` | Families, scale, weights, line heights | `Kit.ty`, embedded fonts, CSS font tokens |
| `extras` | Per scheme, an open map of named colours no role carries (page, chart, brand, sidebar, tints) | `--sp-*` CSS only |
| `gradients` | Per scheme, named linear gradients | `--sp-*` CSS only |
| `space`, `space_extra` | One fixed scale for all surfaces, and the web's extra steps (`05`, `15`, `5`, `7`, `10`, `20`, `24`, `32`) | Layout helpers, CSS |
| `radius`, `radius_extra`, `corners` | Per corner `[tl, tr, br, bl]`: the uniform radius scale, its extra steps (`xxl`), and the notched corner sets | `Kit.radius`, `--sp-radius-*`, `--sp-corners-*` |
| `elevation`, `elevation_dark` | Shadow lists per level; dark defaults to the shared lists | `Kit.elevation`, `--sp-shadow-*` |
| `shadows` | Named shadow stacks whose layer colours are colour expressions | `--sp-shadow-card` and the other named stacks |
| `motion` | Named springs (duration, bounce) and loops: control, hover, press, overlay, disclosure, reflow, morph, pulse; plain durations, easings and transitions the web names | `Kit.motion`, `ui_theme::Motion`, `--sp-motion-*`, `--sp-duration-*`, `--sp-ease-*`, `--sp-transition-*` (`03-motion.md`) |
| `waivers` | Contrast pairs the brand ships below threshold, each with a floor, reason and date | `validate` |
| `glyphs` | Icon set reference | `Kit.glyph` |
| `metrics` | Control heights by size, minimum hit target | `Kit.metrics` |
| `css` | Alias table mapping roles to today's `--sp-*` names, so web consumers do not change | `themegen` |

### 2.1 Colour expressions

A colour is one of: `{"oklch": [l, c, h], "alpha"?}`, `{"ramp", "step", "alpha"?}`, `{"role", "alpha"?}`, `{"extra", "alpha"?}`, `"transparent"`, or `{"mix": [a, b], "ratio", "alpha"?}`, which is `color-mix(in oklch, a ratio, b)`. A mix of two colours needs both opaque. A mix with `transparent` keeps the other operand's colour and multiplies its alpha by that operand's share, as `color-mix` does; a mix's own `alpha` multiplies the result. Extras may refer to roles, ramps and other extras; a role may not refer to an extra, so the role set a toolkit reads stays closed. `extras` and `gradients` must name the same keys in both schemes.

### 2.2 Scales and type

The fixed scales are closed sets; a toolkit reads them unchanged. The web's further steps live in open maps keyed by the site's own step name, and a key that repeats a fixed step is refused. We chose open maps beside the fixed scale over adding fixed steps, so a toolkit's step enums do not grow with the web's. A font size is a px number or `{"min", "rem", "vw", "max"}` (bounds in px); a toolkit reads the fixed value or `max`, CSS gets `clamp(min, rem + vw, max)` with the bounds in rem. `type.extra_sizes` holds sizes outside the fixed scale and `type.tracking` letter spacing in em.

### 2.3 Motion

`motion.durations` are plain durations in ms; `motion.easings` are CSS keywords (`linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`) or `{"cubic_bezier": [x1, y1, x2, y2]}`; `motion.transitions` pair a duration name with an easing name. A spring has two css targets: `spring` writes its settle duration and `spring_easing` its `linear()` easing. `--sp-animation-*` names are durations.

### 2.4 Contrast waivers

Each waiver names `scheme`, `fg`, `bg`, the measured ratio it accepts as `floor`, a `reason` and a `date` (`YYYY-MM-DD`). `validate` returns a report: a failing pair with a waiver whose floor it meets is listed as waived, not a violation. A waiver whose pair now passes (stale), whose pair measures below the floor (broken), that names no pair in the table, or that repeats another, is a violation, so the list only shrinks.

### 2.5 What is not theme data

Layout constants (z-index layers, container and sidebar widths, density, header height, scrollbar width, borders' widths) do not vary by brand or scheme. They are not in the declaration and there is no literal escape hatch for them; the template keeps them in a hand-written layout CSS file.

### 2.6 The css alias table

`css` maps each `--sp-*` name to one target: a role, ramp step, extra, gradient, channels of a role or extra (`rgb` as `r, g, b`, `hsl` as `h, s%, l%`, or `hue`), a space, radius or corner step, an elevation level or named shadow, a spring's duration or easing, a loop, a duration, easing or transition, a font stack, size, weight, leading, tracking, glyph or control size. `css_table` returns the rows in name order as (name, light text, dark text); colours are written as `oklch()` text from the authored values, numbers with at most four decimals, so the generator formats and nothing else. `resolve` renders the table once, so an alias naming nothing fails at resolve.

Fonts and icons sit beside the file (`themes/<brand>/{fonts,icons}/`) and are embedded; headless output depends on embedded fonts only.

## 3. Core: data and pure functions

In the template crate `systemprompt-theme-decl` (`extensions/ui/crates/theme-decl`), whose only dependencies are `serde`, `serde_json`, `schemars`, `sha2` and `thiserror`; the crate path is `systemprompt_theme_decl`. Core holds no theme declaration. Toolkit-free: no window, GPU or font crate, and no other workspace crate, so a generator links it alone. This extends `../../harness/architecture/03-composition-contract.md` section 3.4 and section 8; it is not a parallel contract.

| Item | Does |
|---|---|
| `ThemeDecl { schema, id, name, ramps, schemes { light, dark }, ty, space, radius, elevation, motion, glyphs, metrics }` | `serde`-readable; JSON schema by `schemars` |
| `resolve(&ThemeDecl) -> ResolvedTheme` | OKLCH to sRGB with gamut fit; `color-mix` evaluation; references followed with cycle detection. Ported from `systemprompt_palette.py`, which is then deleted |
| `validate(&ResolvedTheme) -> Report` | The contrast pair table: 4.5 for text, 3.0 for large text, icons, borders and focus. Large text is headings, display type and the brand name: `text.primary` and `text.accent` on `surface.active`, and `accent.base` on `surface.app` and `surface.panel`; every role set; no reference cycle. Reuses `contrast_ratio`, `AA_TEXT` and `AA_LARGE`, moved from `extensions/harness/theme/src/color.rs` |
| `spring_css_linear(duration, bounce)` | A pure sampler for CSS `linear()` easing, so the CSS generator needs no toolkit (`03-motion.md` section 3) |
| `css_table(&ResolvedTheme)` | The alias table as ordered (name, light, dark) text rows (section 2.6) |
| `digest()` | SHA-256 over canonical JSON, which covers every group; empty added groups are omitted, so older files keep their digest. Every built artefact reports it (G9) |

Precedence is unchanged: user choice, then instance default, then the brand's default; the instance may pin a theme.

## 4. Generated outputs

`extensions/ui/tools/themegen` depends on core only, never on Rune. It writes, each with a header naming its source and the theme digest:

| Output | Path |
|---|---|
| Admin CSS tokens, light and dark | `storage/files/css/admin/01-tokens-*.css` |
| Public-site CSS tokens | `storage/files/css/core/{tokens,variables,page-tokens}.css` |
| Android host colours | `extensions/ui/generated/android/` |
| iOS asset catalogue (launch colours) | `extensions/ui/generated/ios/` |
| JSON schema | `extensions/ui/themes/theme.schema.json` |

`themegen --check` regenerates in memory and fails on any difference or missing header (G2). `tests/unit/web/src/frontend_standards.rs` gains a rule that a token file carries the generated header.

`services/web/config/theme.yaml` keeps branding fields (names, logos, links); its colour and font keys go, read instead from the theme.

## 5. What is removed

| Debt | Stage |
|---|---|
| `systemprompt_palette.py`; hand-typed HSL in `core/variables.css` and `core/tokens.css`; colour and font keys in `theme.yaml`; admin CSS being light only | F1a |
| `ios/Design/BrandPalette.swift` and its test (launch colours come from `generated/ios/`) | F1a |
| `extensions/harness/theme/src/palettes/*.rs`; two themes compiled for one brand | F1b |
| `android/design/`, `ColourTokens.kt`, `ColourTokensTest.kt`, hand-copied `colors.xml` | F5 |
