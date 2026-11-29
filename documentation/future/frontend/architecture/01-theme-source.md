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
| `space` | One scale for all surfaces | Layout helpers, CSS |
| `radius` | Per corner `[tl, tr, br, bl]`, so the brand's notched corner is a token | `Kit.radius`, `--sp-corners-*` |
| `elevation` | Shadow lists per level | `Kit.elevation`, `--sp-shadow-*` |
| `motion` | Named springs (duration, bounce) and loops: control, hover, press, overlay, disclosure, reflow, morph, pulse | `Kit.motion`, `ui_theme::Motion`, `--sp-motion-*-easing` (`03-motion.md`) |
| `glyphs` | Icon set reference | `Kit.glyph` |
| `metrics` | Control heights by size, minimum hit target | `Kit.metrics` |
| `css` | Alias table mapping roles to today's `--sp-*` names, so web consumers do not change | `themegen` |

Fonts and icons sit beside the file (`themes/<brand>/{fonts,icons}/`) and are embedded; headless output depends on embedded fonts only.

## 3. Core: data and pure functions

In the core crate `systemprompt-theme` (`crates/shared/theme`), whose only dependencies are `serde`, `serde_json`, `schemars`, `sha2` and `thiserror`; the crate path is `systemprompt_theme`. Toolkit-free: no window, GPU or font crate, and no other workspace crate, so a generator links it alone. This extends `../../harness/architecture/03-composition-contract.md` section 3.4 and section 8; it is not a parallel contract.

| Item | Does |
|---|---|
| `ThemeDecl { schema, id, name, ramps, schemes { light, dark }, ty, space, radius, elevation, motion, glyphs, metrics }` | `serde`-readable; JSON schema by `schemars` |
| `resolve(&ThemeDecl) -> ResolvedTheme` | OKLCH to sRGB with gamut fit; `color-mix` evaluation; references followed with cycle detection. Ported from `systemprompt_palette.py`, which is then deleted |
| `validate(&ResolvedTheme) -> Vec<Violation>` | The contrast pair table: 4.5 for text, 3.0 for large text, icons, borders and focus. Large text is headings, display type and the brand name: `text.primary` and `text.accent` on `surface.active`, and `accent.base` on `surface.app` and `surface.panel`; every role set; no reference cycle. Reuses `contrast_ratio`, `AA_TEXT` and `AA_LARGE`, moved from `extensions/harness/theme/src/color.rs` |
| `spring_css_linear(duration, bounce)` | A pure sampler for CSS `linear()` easing, so the CSS generator needs no toolkit (`03-motion.md` section 3) |
| `digest()` | SHA-256 over canonical JSON. Every built artefact reports it (G9) |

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
